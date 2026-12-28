// Run only on the disposable Xvfb server created by native-previews.yml.
// This test creates synthetic focus metadata and grabs a test shortcut.
#include "bridge.h"
#include <X11/Xatom.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/shape.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void set_property(Display *d, Window w, const char *key, Atom type, unsigned long value) {
    XChangeProperty(d, w, XInternAtom(d, key, False), type, 32, PropModeReplace,
        (unsigned char *)&value, 1);
    XSync(d, False);
}

static void check_foreground(void *host, Display *d, Window root) {
    Window fixture = XCreateSimpleWindow(d, root, 0, 0, 1024, 768, 0, 0, 0);
    XMapWindow(d, fixture);
    set_property(d, root, "_NET_ACTIVE_WINDOW", XA_WINDOW, fixture);
    // The borderless fixture has no fullscreen hint.
    assert(sd_foreground(host, 1, NULL, 0));
    XResizeWindow(d, fixture, 300, 200);
    XSync(d, False);
    assert(!sd_foreground(host, 1, NULL, 0));
    set_property(d, fixture, "_NET_WM_STATE", XA_ATOM,
        XInternAtom(d, "_NET_WM_STATE_FULLSCREEN", False));
    assert(sd_foreground(host, 1, NULL, 0));
    for (unsigned i = 0; i < 2; ++i) {
        const char *type = i ? "_NET_WM_WINDOW_TYPE_DESKTOP" : "_NET_WM_WINDOW_TYPE_DOCK";
        set_property(d, fixture, "_NET_WM_WINDOW_TYPE", XA_ATOM, XInternAtom(d, type, False));
        assert(!sd_foreground(host, 1, NULL, 0));
    }
    set_property(d, fixture, "_NET_WM_WINDOW_TYPE", XA_ATOM,
        XInternAtom(d, "_NET_WM_WINDOW_TYPE_NORMAL", False));
    char leaf[4096] = "unchanged";
    set_property(d, fixture, "_NET_WM_PID", XA_CARDINAL, (unsigned long)getppid());
    assert(!sd_foreground(host, 0, leaf, sizeof(leaf)) && !leaf[0]);
    char hostname[256] = {0};
    assert(gethostname(hostname, sizeof(hostname) - 1) == 0);
    XTextProperty client = {(unsigned char *)hostname, XA_STRING, 8, strlen(hostname)};
    XSetWMClientMachine(d, fixture, &client);
    XSync(d, False);
    assert(!sd_foreground(host, 0, leaf, sizeof(leaf)) && leaf[0] && !strchr(leaf, '/'));
    // A minimized fullscreen window can retain both hints and its PID.
    XUnmapWindow(d, fixture);
    XSync(d, False);
    assert(!sd_foreground(host, 1, leaf, sizeof(leaf)) && !leaf[0]);
    XDestroyWindow(d, fixture);
    XSync(d, False);
    // A stale active-window property must fail open without an Xlib abort.
    assert(!sd_foreground(host, 1, leaf, sizeof(leaf)) && !leaf[0]);
    XDeleteProperty(d, root, XInternAtom(d, "_NET_ACTIVE_WINDOW", False));
    XSync(d, False);
}

static void check_overlay(void *host, Display *d, Window root) {
    void *overlay = sd_overlay(host, "Sidestep test");
    assert(overlay);
    const uint8_t pixel[4] = {0, 0, 255, 255};
    assert(sd_draw(host, overlay, pixel, 1, 1, (sd_rect){13, 24, 64, 64}, 1, 128));
    Window parent, root_out, *windows = NULL;
    unsigned count;
    assert(XQueryTree(d, root, &root_out, &parent, &windows, &count));
    Window probe = None;
    for (unsigned i = 0; i < count; ++i) {
        char *name = NULL;
        if (XFetchName(d, windows[i], &name) && name) {
            if (!strcmp(name, "Sidestep test")) probe = windows[i];
            XFree(name);
        }
    }
    if (windows) XFree(windows);
    assert(probe != None);
    XWindowAttributes attrs;
    assert(XGetWindowAttributes(d, probe, &attrs) && attrs.depth == 32);
    assert(attrs.x == 13 && attrs.y == 24 && attrs.width == 64 && attrs.height == 64);
    assert(attrs.map_state == IsViewable && attrs.override_redirect);
    int rectangles = -1, order = 0;
    XRectangle *input = XShapeGetRectangles(d, probe, ShapeInput, &rectangles, &order);
    assert(rectangles == 0);
    if (input) XFree(input);
    sd_hide(host, overlay);
    sd_rect area;
    assert(sd_desktop_rect(host, &area));
    assert(area.width == 1024 && area.height == 768);
    assert(XGetWindowAttributes(d, probe, &attrs) && attrs.map_state == IsUnmapped);
    sd_destroy_overlay(host, overlay);
}

int main(void) {
    const char *isolated = getenv("SIDESTEP_ISOLATED_XVFB");
    if (!isolated || strcmp(isolated, "1") != 0) return 2;
    assert(sd_shortcut(sd_shortcut(0, 1), 0) == 3);
    assert(sd_shortcut(sd_shortcut(0, 0), 1) == 2);
    assert(sd_shortcut(sd_shortcut(4, 0), 1) == 6);
    Display *fixture = XOpenDisplay(NULL);
    assert(fixture);
    Window root = DefaultRootWindow(fixture);
    void *host = sd_open();
    assert(host);
    check_foreground(host, fixture, root);
    check_overlay(host, fixture, root);
    assert(sd_set_hotkey(host, 0, 'Z', 3));
    assert(!sd_set_hotkey(host, 1, 'Z', 3));
    assert(sd_set_hotkey(host, 1, 'X', 3));
    assert(!sd_set_hotkey(host, 0, 'X', 3));
    assert(!sd_set_hotkey(host, 1, 'Z', 3));
    assert(sd_set_hotkey(host, 0, 0, 0) && sd_set_hotkey(host, 1, 'Z', 3));
    sd_close(host);
    host = sd_open();
    assert(host && sd_set_hotkey(host, 0, 'Z', 3));
    sd_close(host);
    XCloseDisplay(fixture);
    puts("X11 overlay, input shape, foreground, shortcut conflicts and cleanup passed");
    return 0;
}
