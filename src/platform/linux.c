#include "bridge.h"
#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <X11/XKBlib.h>
#include <X11/keysym.h>
#include <X11/extensions/Xfixes.h>
#include <X11/extensions/Xrender.h>
#include <X11/extensions/Xrandr.h>
#include <X11/extensions/shape.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <unistd.h>

typedef struct { KeyCode key; unsigned modifiers; } shortcut;
typedef struct overlay {
    Window win;
    int shown;
    struct overlay *next;
} overlay;

typedef struct {
    Display *d;
    int screen;
    Window root;
    Visual *visual;
    Colormap colormap;
    Atom active, state, fullscreen, pid, compositor, window_type, desktop_type, dock_type;
    XErrorHandler previous_error_handler;
    int monitor_query;
    unsigned pressed;
    unsigned ignored_mods;
    shortcut hotkeys[2];
    overlay *overlays;
} desktop;

static int xerror;
static int on_error(Display *d, XErrorEvent *event) {
    (void)d;
    // A client may close between reading _NET_ACTIVE_WINDOW and querying it.
    // The hotkey grab path also checks synchronous BadAccess explicitly.
    xerror = event->error_code;
    return 0;
}

static unsigned modifier_for_key(Display *d, KeySym symbol) {
    KeyCode key = XKeysymToKeycode(d, symbol);
    XModifierKeymap *map = XGetModifierMapping(d);
    unsigned result = 0;
    if (map != NULL) {
        for (int i = 0; i < 8; i++)
            for (int j = 0; j < map->max_keypermod; j++)
                if (key != 0 && map->modifiermap[i * map->max_keypermod + j] == key)
                    result |= 1U << i;
        XFreeModifiermap(map);
    }
    return result;
}

void *sd_open(void) {
    desktop *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
    s->d = XOpenDisplay(NULL);
    if (!s->d) {
        free(s);
        return NULL;
    }
    s->previous_error_handler = XSetErrorHandler(on_error);
    s->screen = DefaultScreen(s->d);
    s->root = RootWindow(s->d, s->screen);
    int event_base, error_base, major = 2, minor = 0;
    if (!XFixesQueryExtension(s->d, &event_base, &error_base) ||
        !XFixesQueryVersion(s->d, &major, &minor) || major < 2 ||
        !XRenderQueryExtension(s->d, &event_base, &error_base)) {
        sd_close(s);
        return NULL;
    }
    XVisualInfo query = { .screen = s->screen, .depth = 32, .class = TrueColor };
    int count = 0;
    XVisualInfo *visuals = XGetVisualInfo(s->d, VisualScreenMask | VisualDepthMask | VisualClassMask, &query, &count);
    for (int i = 0; i < count; i++) {
        XRenderPictFormat *fmt = XRenderFindVisualFormat(s->d, visuals[i].visual);
        if (fmt && fmt->type == PictTypeDirect && fmt->direct.alpha == 24 &&
            fmt->direct.alphaMask == 255 && fmt->direct.red == 16 &&
            fmt->direct.green == 8 && fmt->direct.blue == 0 &&
            fmt->direct.redMask == 255 && fmt->direct.greenMask == 255 && fmt->direct.blueMask == 255) {
            s->visual = visuals[i].visual;
            break;
        }
    }
    if (visuals) XFree(visuals);
    char compositor[48];
    snprintf(compositor, sizeof(compositor), "_NET_WM_CM_S%d", s->screen);
    s->compositor = XInternAtom(s->d, compositor, False);
    if (!s->visual || XGetSelectionOwner(s->d, s->compositor) == None) {
        sd_close(s);
        return NULL;
    }
    s->colormap = XCreateColormap(s->d, s->root, s->visual, AllocNone);
    s->active = XInternAtom(s->d, "_NET_ACTIVE_WINDOW", False);
    s->state = XInternAtom(s->d, "_NET_WM_STATE", False);
    s->fullscreen = XInternAtom(s->d, "_NET_WM_STATE_FULLSCREEN", False);
    s->pid = XInternAtom(s->d, "_NET_WM_PID", False);
    s->window_type = XInternAtom(s->d, "_NET_WM_WINDOW_TYPE", False);
    s->desktop_type = XInternAtom(s->d, "_NET_WM_WINDOW_TYPE_DESKTOP", False);
    s->dock_type = XInternAtom(s->d, "_NET_WM_WINDOW_TYPE_DOCK", False);
    s->monitor_query = XRRQueryExtension(s->d, &event_base, &error_base) &&
        XRRQueryVersion(s->d, &major, &minor) &&
        (major > 1 || (major == 1 && minor >= 5));
    Bool detectable = False;
    XkbSetDetectableAutoRepeat(s->d, True, &detectable);
    s->ignored_mods = (LockMask | modifier_for_key(s->d, XK_Num_Lock) |
        modifier_for_key(s->d, XK_Scroll_Lock)) & ~(ControlMask | ShiftMask | Mod1Mask);
    // Keep stationary override-redirect overlays above newly mapped or raised
    // windows too. This mask is nonexclusive and leaves window management alone.
    XSelectInput(s->d, s->root, SubstructureNotifyMask);
    return s;
}

void sd_close(void *desktop_handle) {
    desktop *s = desktop_handle;
    if (s->colormap) XFreeColormap(s->d, s->colormap);
    XCloseDisplay(s->d);
    XSetErrorHandler(s->previous_error_handler);
    free(s);
}

void *sd_overlay(void *desktop_handle, const char *title) {
    desktop *s = desktop_handle;
    overlay *o = calloc(1, sizeof(*o));
    if (!o) return NULL;
    XSetWindowAttributes attr = {
        .colormap = s->colormap, .background_pixel = 0, .border_pixel = 0,
        .override_redirect = True, .event_mask = ExposureMask
    };
    XSync(s->d, False);
    xerror = 0;
    o->win = XCreateWindow(s->d, s->root, 0, 0, 1, 1, 0, 32, InputOutput,
        s->visual, CWColormap | CWBackPixel | CWBorderPixel | CWOverrideRedirect | CWEventMask, &attr);
    XStoreName(s->d, o->win, title);
    sd_interactive(s, o, 0);
    XSync(s->d, False);
    if (xerror || !o->win) {
        if (o->win) XDestroyWindow(s->d, o->win);
        free(o);
        return NULL;
    }
    o->next = s->overlays;
    s->overlays = o;
    return o;
}

void sd_destroy_overlay(void *desktop_handle, void *overlay_handle) {
    desktop *s = desktop_handle;
    overlay *o = overlay_handle;
    overlay **link = &s->overlays;
    while (*link && *link != o) link = &(*link)->next;
    if (*link) *link = o->next;
    XDestroyWindow(s->d, o->win);
    free(o);
}

int sd_draw(void *desktop_handle, void *overlay_handle, const uint8_t *bgra,
            int width, int height, sd_rect r, int sharp, uint8_t alpha) {
    desktop *s = desktop_handle;
    overlay *o = overlay_handle;
    if (XGetSelectionOwner(s->d, s->compositor) == None) return 0;
    xerror = 0;
    Pixmap pixels = XCreatePixmap(s->d, s->root, r.width, r.height, 32);
    XImage *out = XCreateImage(s->d, s->visual, 32, ZPixmap, 0, NULL,
        r.width, r.height, 32, 0);
    if (!out) {
        XFreePixmap(s->d, pixels);
        return 0;
    }
    out->data = calloc((size_t)out->bytes_per_line, r.height);
    if (!out->data) {
        XDestroyImage(out);
        XFreePixmap(s->d, pixels);
        return 0;
    }
    // The probe uses nearest-neighbor scaling. Premultiplied channels are
    // attenuated with the same opacity as alpha for correct composition.
    (void)sharp;
    for (int y = 0; y < r.height; y++) {
        for (int x = 0; x < r.width; x++) {
            const uint8_t *p = bgra + 4 * ((size_t)(y * height / r.height) * width + x * width / r.width);
            unsigned long value = 0;
            for (unsigned k = 0; k < 4; k++)
                value |= (unsigned long)((p[k] * alpha + 127) / 255) << (8 * k);
            XPutPixel(out, x, y, value);
        }
    }
    GC gc = XCreateGC(s->d, pixels, 0, NULL);
    if (!gc) {
        XDestroyImage(out);
        XFreePixmap(s->d, pixels);
        return 0;
    }
    XPutImage(s->d, pixels, gc, out, 0, 0, 0, 0, r.width, r.height);
    XFreeGC(s->d, gc);
    XDestroyImage(out);
    XMoveResizeWindow(s->d, o->win, r.x, r.y, r.width, r.height);
    XSetWindowBackgroundPixmap(s->d, o->win, pixels);
    XFreePixmap(s->d, pixels);
    if (!o->shown) {
        XMapRaised(s->d, o->win);
        o->shown = 1;
    } else {
        XRaiseWindow(s->d, o->win);
    }
    XClearWindow(s->d, o->win);
    XSync(s->d, False);
    return !xerror;
}

void sd_hide(void *desktop_handle, void *overlay_handle) {
    desktop *s = desktop_handle;
    overlay *o = overlay_handle;
    if (o->shown) {
        XUnmapWindow(s->d, o->win);
        o->shown = 0;
        XFlush(s->d);
    }
}

void sd_interactive(void *desktop_handle, void *overlay_handle, int interactive) {
    desktop *s = desktop_handle;
    overlay *o = overlay_handle;
    XserverRegion region = interactive ? None : XFixesCreateRegion(s->d, NULL, 0);
    XFixesSetWindowShapeRegion(s->d, o->win, ShapeInput, 0, 0, region);
    if (region) XFixesDestroyRegion(s->d, region);
}

void sd_release_pointer(void *desktop_handle, void *overlay_handle) {
    // This probe never acquires a pointer grab.
    (void)desktop_handle;
    (void)overlay_handle;
}

static unsigned long *property(desktop *s, Window w, Atom key, Atom type, long limit, unsigned long *count) {
    unsigned char *data = NULL;
    Atom actual;
    int format;
    unsigned long remaining;
    *count = 0;
    if (XGetWindowProperty(s->d, w, key, 0, limit, False, type,
            &actual, &format, count, &remaining, &data) != Success ||
        actual != type || format != 32 || !data) {
        if (data) XFree(data);
        *count = 0;
        return NULL;
    }
    return (unsigned long *)data;
}

// PIDs belong to the client machine, which need not be the X server or
// this process's host. Never look up a remote client's PID in local /proc.
static int local_client(desktop *s, Window w) {
    XTextProperty machine = {0};
    if (!XGetWMClientMachine(s->d, w, &machine)) return 0;
    char local[256] = {0};
    int result = 0;
    if (machine.value && machine.encoding == XA_STRING && machine.format == 8 &&
        machine.nitems > 0 && machine.nitems < sizeof(local) &&
        gethostname(local, sizeof(local) - 1) == 0) {
        const char *host = (const char *)machine.value;
        result = strlen(host) == machine.nitems && !strcasecmp(host, local);
    }
    if (machine.value) XFree(machine.value);
    return result;
}

static int covers_monitor(desktop *s, Window w, const XWindowAttributes *attr) {
    Window child;
    int x, y;
    if (!XTranslateCoordinates(s->d, w, s->root, 0, 0, &x, &y, &child))
        return 0;
    if (s->monitor_query) {
        int count = 0;
        XRRMonitorInfo *monitors = XRRGetMonitors(s->d, s->root, True, &count);
        if (monitors) {
            int covers = 0;
            for (int i = 0; i < count; ++i) {
                XRRMonitorInfo m = monitors[i];
                if (m.width > 0 && m.height > 0 &&
                    x <= m.x && y <= m.y && x + attr->width >= m.x + m.width &&
                    y + attr->height >= m.y + m.height) covers = 1;
            }
            XRRFreeMonitors(monitors);
            if (count > 0) return covers;
        }
    }
    XWindowAttributes root;
    return XGetWindowAttributes(s->d, s->root, &root) && x <= 0 && y <= 0 &&
        x + attr->width >= root.width && y + attr->height >= root.height;
}

int sd_foreground(void *desktop_handle, int check_fullscreen, char *exe, size_t capacity) {
    desktop *s = desktop_handle;
    unsigned long count;
    unsigned long *active = property(s, s->root, s->active, XA_WINDOW, 1, &count);
    Window w = count ? active[0] : None;
    if (active) XFree(active);
    if (exe && capacity) exe[0] = 0;
    if (!w || w == s->root) return 0;
    // The WM can leave _NET_ACTIVE_WINDOW pointing at a minimized client.
    // Check before trusting either the fullscreen hint or the PID.
    XWindowAttributes attr;
    if (!XGetWindowAttributes(s->d, w, &attr) ||
        attr.map_state != IsViewable || attr.override_redirect) return 0;
    unsigned long *types = property(s, w, s->window_type, XA_ATOM, 32, &count);
    int shell = 0;
    for (unsigned long i = 0; i < count; i++)
        shell |= types[i] == s->desktop_type || types[i] == s->dock_type;
    if (types) XFree(types);
    if (shell) return 0;
    unsigned long owner = 0;
    if (exe && capacity) {
        unsigned long *pid = property(s, w, s->pid, XA_CARDINAL, 1, &count);
        if (count) owner = pid[0];
        if (pid) XFree(pid);
    }
    if (owner && local_client(s, w)) {
        if (owner == (unsigned long)getpid()) return 0;
        char path[64], name[4096];
        snprintf(path, sizeof(path), "/proc/%lu/exe", owner);
        ssize_t length = readlink(path, name, sizeof(name) - 1);
        if (length > 0 && (size_t)length < sizeof(name) - 1) {
            name[length] = 0;
            const char *base = strrchr(name, '/');
            base = base ? base + 1 : name;
            if (strlen(base) < capacity) strcpy(exe, base);
        }
    }
    int full = 0;
    if (check_fullscreen) {
        unsigned long *atoms = property(s, w, s->state, XA_ATOM, 64, &count);
        for (unsigned long i = 0; i < count; i++)
            full |= atoms[i] == s->fullscreen;
        if (atoms) XFree(atoms);
        if (!full) full = covers_monitor(s, w, &attr);
    }
    return full;
}

int sd_capturing(void *desktop_handle) {
    // X11 does not expose a reliable capture-selector or screenshot signal.
    (void)desktop_handle;
    return 0;
}

static int has_field(const char *supply, const char *field, const char *expected) {
    char path[512], value[32];
    snprintf(path, sizeof(path), "/sys/class/power_supply/%s/%s", supply, field);
    FILE *file = fopen(path, "r");
    if (!file) return 0;
    int matches = fgets(value, sizeof(value), file) && strcmp(value, expected) == 0;
    fclose(file);
    return matches;
}

int sd_on_battery(void *desktop_handle) {
    (void)desktop_handle;
    DIR *dir = opendir("/sys/class/power_supply");
    if (!dir) return 0;
    int discharging = 0;
    for (struct dirent *de = readdir(dir); de && !discharging; de = readdir(dir)) {
        if (de->d_name[0] == '.') continue;
        discharging = has_field(de->d_name, "type", "Battery\n") &&
            !has_field(de->d_name, "scope", "Device\n") &&
            has_field(de->d_name, "status", "Discharging\n");
    }
    closedir(dir);
    return discharging;
}

int sd_accessibility(void *desktop_handle) {
    // X11 has no common desktop-wide accessibility preference API.
    (void)desktop_handle;
    return 0;
}

static void grab(desktop *s, shortcut c, int enabled) {
    for (unsigned k = s->ignored_mods;; k = (k - 1U) & s->ignored_mods) {
        if (enabled)
            XGrabKey(s->d, c.key, c.modifiers | k, s->root, False, GrabModeAsync, GrabModeAsync);
        else
            XUngrabKey(s->d, c.key, c.modifiers | k, s->root);
        if (!k) break;
    }
}

int sd_set_hotkey(void *desktop_handle, unsigned slot, unsigned vk, unsigned mods) {
    desktop *s = desktop_handle;
    if (slot >= 2) return 0;
    shortcut old = s->hotkeys[slot];
    shortcut next = {0};
    if (vk != 0) {
        KeySym sym = vk >= 0x70 ? XK_F1 + vk - 0x70 : vk;
        next.key = XKeysymToKeycode(s->d, sym);
        next.modifiers = ((mods & 1) ? Mod1Mask : 0) | ((mods & 2) ? ControlMask : 0) |
            ((mods & 4) ? ShiftMask : 0);
        if (!next.key) return 0;
        if (old.key == next.key && old.modifiers == next.modifiers) return 1;
        shortcut other = s->hotkeys[1 - slot];
        if (other.key == next.key && other.modifiers == next.modifiers) return 0;
        XSync(s->d, False);
        xerror = 0;
        grab(s, next, 1);
        XSync(s->d, False);
        if (xerror) {
            grab(s, next, 0);
            XSync(s->d, False);
            return 0;
        }
    }
    if (old.key) {
        grab(s, old, 0);
        XSync(s->d, False);
    }
    s->pressed &= ~(1U << slot);
    s->hotkeys[slot] = next;
    return 1;
}

void sd_tray_tip(void *desktop_handle, const char *detail) {
    (void)desktop_handle;
    (void)detail;
}

void sd_refresh_tray(void *desktop_handle) {
    // Tray integration is reserved for a StatusNotifierItem implementation.
    (void)desktop_handle;
}

void sd_set_tray_labels(void *desktop_handle, const char *toggle, const char *summon, const char *quit) {
    (void)desktop_handle;
    (void)toggle;
    (void)summon;
    (void)quit;
}

int sd_desktop_rect(void *desktop_handle, sd_rect *r) {
    desktop *s = desktop_handle;
    if (XGetSelectionOwner(s->d, s->compositor) == None) return 0;
    if (s->monitor_query) {
        int count = 0;
        XRRMonitorInfo *monitors = XRRGetMonitors(s->d, s->root, True, &count);
        if (monitors) {
            int found = 0;
            for (int i = 0; i < count; ++i) {
                XRRMonitorInfo m = monitors[i];
                if (m.width <= 0 || m.height <= 0) continue;
                if (!found || m.primary) {
                    *r = (sd_rect){m.x, m.y, m.width, m.height};
                    found = 1;
                }
                if (m.primary) break;
            }
            XRRFreeMonitors(monitors);
            if (found) return 1;
        }
    }
    XWindowAttributes attrs;
    if (!XGetWindowAttributes(s->d, s->root, &attrs)) return 0;
    *r = (sd_rect){ 0, 0, attrs.width, attrs.height };
    return 1;
}

int sd_pointer(void *desktop_handle, int *x, int *y) {
    desktop *s = desktop_handle;
    Window root, child;
    int wx, wy;
    unsigned mask;
    return XQueryPointer(s->d, s->root, &root, &child, x, y, &wx, &wy, &mask);
}

unsigned sd_pump(void *desktop_handle) {
    desktop *s = desktop_handle;
    unsigned pending = 0;
    int restack = 0;
    for (unsigned n = 0; n < 256 && XPending(s->d); ++n) {
        XEvent event;
        XNextEvent(s->d, &event);
        Window changed = None;
        if (event.type == MapNotify) changed = event.xmap.window;
        if (event.type == ConfigureNotify) changed = event.xconfigure.window;
        if (changed) {
            const overlay *o = s->overlays;
            while (o && changed != o->win) o = o->next;
            if (!o) restack = 1;
        }
        if (event.type != KeyPress && event.type != KeyRelease) continue;
        // Older servers report autorepeat as a synthetic release/press pair.
        if (event.type == KeyRelease && XPending(s->d)) {
            XEvent next;
            XPeekEvent(s->d, &next);
            if (next.type == KeyPress && next.xkey.keycode == event.xkey.keycode &&
                next.xkey.time == event.xkey.time) continue;
        }
        for (unsigned slot = 0; slot < 2; slot++) {
            shortcut c = s->hotkeys[slot];
            if (!c.key || event.xkey.keycode != c.key) continue;
            unsigned bit = 1U << slot;
            if (event.type == KeyRelease) {
                s->pressed &= ~bit;
            } else if (!(s->pressed & bit) &&
                       (event.xkey.state & 0xffU & ~s->ignored_mods) == c.modifiers) {
                s->pressed |= bit;
                pending = sd_shortcut(pending, slot);
            }
        }
    }
    if (restack) {
        for (const overlay *o = s->overlays; o; o = o->next)
            if (o->shown) XRaiseWindow(s->d, o->win);
        XFlush(s->d);
    }
    return pending;
}
