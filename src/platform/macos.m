#import "bridge.h"
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/ps/IOPowerSources.h>
#import <IOKit/ps/IOPSKeys.h>
#include <string.h>

static const OSType signature = 'Side';

@interface SidestepDesktop : NSObject {
@public
    EventHotKeyRef keys[2];
    EventHotKeyRef rollback[2];
    unsigned ids[2];
    unsigned codes[2];
    unsigned modifiers[2];
    unsigned pending;
    unsigned pressed;
    EventHandlerRef handler;
    NSStatusItem *tray;
    NSMenuItem *statusRow;
}
- (void)toggle:(id)sender;
- (void)summon:(id)sender;
- (void)quit:(id)sender;
@end

@implementation SidestepDesktop
- (void)toggle:(id)sender { (void)sender; pending = sd_shortcut(pending, 0); }
- (void)summon:(id)sender { (void)sender; pending = sd_shortcut(pending, 1); }
- (void)quit:(id)sender { (void)sender; pending |= 4; }
@end

static OSStatus hotkey(EventHandlerCallRef next, EventRef event, void *data) {
    (void)next;
    SidestepDesktop *s = (__bridge SidestepDesktop *)data;
    EventHotKeyID key = {0};
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL,
                          sizeof(key), NULL, &key) == noErr &&
        key.signature == signature && key.id >= 1 && key.id <= 4) {
        unsigned slot = (key.id - 1) % 2;
        if (s->ids[slot] != key.id) return eventNotHandledErr;
        unsigned bit = 1U << slot;
        if (GetEventKind(event) == kEventHotKeyReleased) {
            s->pressed &= ~bit;
        } else if (!(s->pressed & bit)) {
            s->pressed |= bit;
            s->pending = sd_shortcut(s->pending, slot);
        }
        return noErr;
    }
    return eventNotHandledErr;
}

static void menu_item(NSMenu *menu, SidestepDesktop *s, NSString *title, SEL action) {
    NSMenuItem *item = [menu addItemWithTitle:title action:action keyEquivalent:@""];
    item.target = s;
}

void *sd_open(void) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [app finishLaunching];
        SidestepDesktop *s = [SidestepDesktop new];
        if (!s) return NULL;
        EventTypeSpec types[] = {
            { kEventClassKeyboard, kEventHotKeyPressed },
            { kEventClassKeyboard, kEventHotKeyReleased }
        };
        if (InstallEventHandler(GetApplicationEventTarget(), hotkey, 2, types,
                               (__bridge void *)s, &s->handler) != noErr)
            s->handler = NULL;
        return (void *)CFBridgingRetain(s);
    }
}

void sd_close(void *desktop) {
    @autoreleasepool {
        SidestepDesktop *s = CFBridgingRelease(desktop);
        for (unsigned i = 0; i < 2; i++) {
            if (s->keys[i]) UnregisterEventHotKey(s->keys[i]);
            if (s->rollback[i]) UnregisterEventHotKey(s->rollback[i]);
        }
        if (s->handler) RemoveEventHandler(s->handler);
        if (s->tray) [[NSStatusBar systemStatusBar] removeStatusItem:s->tray];
    }
}

void *sd_overlay(void *desktop, const char *title) {
    (void)desktop;
    @autoreleasepool {
        NSWindow *w = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(0, 0, 1, 1)
            styleMask:NSWindowStyleMaskBorderless
            backing:NSBackingStoreBuffered defer:NO];
        w.releasedWhenClosed = NO;
        w.title = [NSString stringWithUTF8String:title] ?: @"Sidestep";
        w.backgroundColor = NSColor.clearColor;
        w.opaque = NO;
        w.hasShadow = NO;
        w.level = NSFloatingWindowLevel;
        w.ignoresMouseEvents = YES;
        w.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
            NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorStationary |
            NSWindowCollectionBehaviorIgnoresCycle;
        NSImageView *view = [[NSImageView alloc] initWithFrame:NSMakeRect(0, 0, 1, 1)];
        view.imageScaling = NSImageScaleAxesIndependently;
        view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        w.contentView = view;
        return (void *)CFBridgingRetain(w);
    }
}

void sd_destroy_overlay(void *desktop, void *overlay) {
    (void)desktop;
    @autoreleasepool {
        NSWindow *w = CFBridgingRelease(overlay);
        [w close];
    }
}

int sd_draw(void *desktop, void *overlay, const uint8_t *bgra,
            int width, int height, sd_rect r, int sharp, uint8_t alpha) {
    (void)desktop;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)overlay;
        CFDataRef pixels = CFDataCreate(NULL, bgra, (CFIndex)width * height * 4);
        if (!pixels) return 0;
        CGDataProviderRef provider = CGDataProviderCreateWithCFData(pixels);
        CFRelease(pixels);
        if (!provider) return 0;
        CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
        if (!space) {
            CGDataProviderRelease(provider);
            return 0;
        }
        CGImageRef cg = CGImageCreate(width, height, 8, 32, width * 4, space,
            kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst,
            provider, NULL, !sharp, kCGRenderingIntentDefault);
        CGColorSpaceRelease(space);
        CGDataProviderRelease(provider);
        if (!cg) return 0;
        NSImageView *view = (NSImageView *)w.contentView;
        view.image = [[NSImage alloc] initWithCGImage:cg size:NSMakeSize(width, height)];
        CGImageRelease(cg);
        NSScreen *screen = NSScreen.screens.firstObject;
        if (!screen) return 0;
        // The probe uses desktop coordinates with the origin at the top left.
        [w setFrame:NSMakeRect(r.x, NSMaxY(screen.frame) - r.y - r.height,
                              r.width, r.height) display:YES];
        w.alphaValue = alpha / 255.0;
        if (!w.visible) [w orderFrontRegardless];
        return 1;
    }
}

void sd_hide(void *desktop, void *overlay) {
    (void)desktop;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)overlay;
        if (w.visible) [w orderOut:nil];
    }
}

void sd_interactive(void *desktop, void *overlay, int interactive) {
    (void)desktop;
    NSWindow *w = (__bridge NSWindow *)overlay;
    w.ignoresMouseEvents = !interactive;
}

void sd_release_pointer(void *desktop, void *overlay) {
    // AppKit does not use an explicit mouse grab in the probe.
    (void)desktop;
    (void)overlay;
}

static int covers_a_screen(CGRect window) {
    uint32_t count = 0;
    CGDirectDisplayID displays[32];
    if (CGGetActiveDisplayList(32, displays, &count) != kCGErrorSuccess) return 0;
    for (uint32_t i = 0; i < count; i++)
        if (CGRectContainsRect(CGRectInset(window, -1, -1), CGDisplayBounds(displays[i])))
            return 1;
    return 0;
}

int sd_foreground(void *desktop, int check_fullscreen, char *exe, size_t capacity) {
    (void)desktop;
    @autoreleasepool {
        if (exe && capacity) exe[0] = 0;
        NSRunningApplication *app = NSWorkspace.sharedWorkspace.frontmostApplication;
        if (!app || app.processIdentifier <= 0 ||
            app.processIdentifier == NSProcessInfo.processInfo.processIdentifier)
            return 0;
        if (exe && capacity) {
            NSString *names[] = {app.executableURL.lastPathComponent,
                                 app.bundleURL.lastPathComponent, app.bundleIdentifier};
            for (unsigned i = 0; i < 3; i++) {
                const char *name = names[i].UTF8String;
                if (!name || !*name) continue;
                size_t len = strlen(name) + 1;
                if (len > capacity) continue;
                memcpy(exe, name, len);
                exe += len;
                capacity -= len;
            }
        }
        if (!check_fullscreen || [app.bundleIdentifier isEqualToString:@"com.apple.finder"] ||
            [app.bundleIdentifier isEqualToString:@"com.apple.dock"] ||
            [app.bundleIdentifier isEqualToString:@"com.apple.systemuiserver"]) return 0;
        NSArray<NSDictionary *> *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
             kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
        for (NSDictionary *w in windows) {
            NSNumber *pid = w[(__bridge NSString *)kCGWindowOwnerPID];
            NSNumber *layer = w[(__bridge NSString *)kCGWindowLayer];
            if (!pid || !layer || pid.intValue != app.processIdentifier || layer.intValue != 0)
                continue;
            CGRect bounds;
            NSDictionary *raw = w[(__bridge NSString *)kCGWindowBounds];
            // Front-to-back order matters when the same application has
            // a normal focused window and a background fullscreen window.
            if (!raw || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)raw, &bounds))
                return 0;
            return !CGRectIsEmpty(bounds) && covers_a_screen(bounds);
        }
        return 0;
    }
}

int sd_capturing(void *desktop) {
    (void)desktop;
    @autoreleasepool {
        NSString *bundle = NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier;
        // Restrict suppression to the separate, foreground selection utility.
        // Never use NSWindow sharing restrictions.
        return [bundle isEqualToString:@"com.apple.screencaptureui"];
    }
}

int sd_on_battery(void *desktop) {
    (void)desktop;
    CFTypeRef snapshot = IOPSCopyPowerSourcesInfo();
    if (!snapshot) return 0;
    CFStringRef source = IOPSGetProvidingPowerSourceType(snapshot);
    int battery = source && CFEqual(source, CFSTR(kIOPSBatteryPowerValue));
    CFRelease(snapshot);
    return battery;
}

int sd_accessibility(void *desktop) {
    (void)desktop;
    @autoreleasepool {
        NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
        return (workspace.accessibilityDisplayShouldReduceMotion ? 1 : 0) |
            (workspace.accessibilityDisplayShouldIncreaseContrast ? 2 : 0);
    }
}

static int keycode(unsigned vk) {
    static const int letters[] = {
        kVK_ANSI_A, kVK_ANSI_B, kVK_ANSI_C, kVK_ANSI_D, kVK_ANSI_E, kVK_ANSI_F,
        kVK_ANSI_G, kVK_ANSI_H, kVK_ANSI_I, kVK_ANSI_J, kVK_ANSI_K, kVK_ANSI_L,
        kVK_ANSI_M, kVK_ANSI_N, kVK_ANSI_O, kVK_ANSI_P, kVK_ANSI_Q, kVK_ANSI_R,
        kVK_ANSI_S, kVK_ANSI_T, kVK_ANSI_U, kVK_ANSI_V, kVK_ANSI_W, kVK_ANSI_X,
        kVK_ANSI_Y, kVK_ANSI_Z
    };
    static const int numbers[] = {
        kVK_ANSI_0, kVK_ANSI_1, kVK_ANSI_2, kVK_ANSI_3, kVK_ANSI_4, kVK_ANSI_5,
        kVK_ANSI_6, kVK_ANSI_7, kVK_ANSI_8, kVK_ANSI_9
    };
    static const int functions[] = {
        kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7, kVK_F8, kVK_F9, kVK_F10, kVK_F11
    };
    if (vk >= 'A' && vk <= 'Z') return letters[vk - 'A'];
    if (vk >= '0' && vk <= '9') return numbers[vk - '0'];
    if (vk >= 0x70 && vk <= 0x7a) return functions[vk - 0x70];
    return -1;
}

int sd_set_hotkey(void *desktop, unsigned slot, unsigned vk, unsigned mods) {
    SidestepDesktop *s = (__bridge SidestepDesktop *)desktop;
    if (slot >= 2) return 0;
    if (s->rollback[slot]) {
        if (UnregisterEventHotKey(s->rollback[slot]) != noErr) return 0;
        s->rollback[slot] = NULL;
    }
    if (s->codes[slot] == vk && s->modifiers[slot] == mods) return 1;
    if (vk && s->codes[1 - slot] == vk && s->modifiers[1 - slot] == mods) return 0;
    EventHotKeyRef replacement = NULL;
    // A replacement must never dispatch through the old registration if
    // removing the old chord or rolling the new one back fails.
    unsigned replacement_id = slot + 1;
    if (s->ids[slot] == replacement_id) replacement_id += 2;
    if (vk) {
        int native = keycode(vk);
        unsigned carbon = ((mods & 1) ? optionKey : 0) | ((mods & 2) ? controlKey : 0) |
                          ((mods & 4) ? shiftKey : 0);
        EventHotKeyID id = { signature, replacement_id };
        if (native < 0 || !s->handler || RegisterEventHotKey(native, carbon, id,
                GetApplicationEventTarget(), 0, &replacement) != noErr) return 0;
    }
    if (s->keys[slot] && UnregisterEventHotKey(s->keys[slot]) != noErr) {
        if (replacement && UnregisterEventHotKey(replacement) != noErr)
            s->rollback[slot] = replacement;
        return 0;
    }
    s->keys[slot] = replacement;
    s->ids[slot] = replacement ? replacement_id : 0;
    s->pressed &= ~(1U << slot);
    s->codes[slot] = vk;
    s->modifiers[slot] = mods;
    return 1;
}

void sd_tray_tip(void *desktop, const char *detail) {
    @autoreleasepool {
        SidestepDesktop *s = (__bridge SidestepDesktop *)desktop;
        s->tray.button.toolTip = detail ? ([NSString stringWithUTF8String:detail] ?: @"Sidestep") : @"Sidestep";
    }
}

void sd_refresh_tray(void *desktop) {
    @autoreleasepool {
        SidestepDesktop *s = (__bridge SidestepDesktop *)desktop;
        if (s->tray) return;
        s->tray = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
        s->tray.button.title = @"Sidestep";
    }
}

void sd_set_tray_labels(void *desktop, const char *toggle, const char *summon, const char *quit) {
    @autoreleasepool {
        SidestepDesktop *s = (__bridge SidestepDesktop *)desktop;
        NSMenu *menu = [[NSMenu alloc] init];
        menu_item(menu, s, [NSString stringWithUTF8String:toggle] ?: @"Show / Hide", @selector(toggle:));
        s->statusRow = [menu addItemWithTitle:@"" action:NULL keyEquivalent:@""];
        s->statusRow.enabled = NO;
        menu_item(menu, s, [NSString stringWithUTF8String:summon] ?: @"Summon Pip", @selector(summon:));
        [menu addItem:NSMenuItem.separatorItem];
        menu_item(menu, s, [NSString stringWithUTF8String:quit] ?: @"Quit", @selector(quit:));
        s->tray.menu = menu;
    }
}

void sd_set_tray_status(void *desktop, const char *label) {
    @autoreleasepool {
        SidestepDesktop *s = (__bridge SidestepDesktop *)desktop;
        s->statusRow.title = [NSString stringWithUTF8String:label] ?: @"";
    }
}

int sd_desktop_rect(void *desktop, sd_rect *r) {
    (void)desktop;
    @autoreleasepool {
        NSScreen *screen = NSScreen.screens.firstObject;
        if (!screen) return 0;
        NSRect visible = screen.visibleFrame;
        *r = (sd_rect){ NSMinX(visible), NSMaxY(screen.frame) - NSMaxY(visible),
                       NSWidth(visible), NSHeight(visible) };
        return 1;
    }
}

int sd_pointer(void *desktop, int *x, int *y) {
    (void)desktop;
    @autoreleasepool {
        NSScreen *screen = NSScreen.screens.firstObject;
        if (!screen) return 0;
        NSPoint p = NSEvent.mouseLocation;
        *x = (int)p.x;
        *y = (int)(NSMaxY(screen.frame) - p.y);
        return 1;
    }
}

unsigned sd_pump(void *desktop) {
    @autoreleasepool {
        SidestepDesktop *s = (__bridge SidestepDesktop *)desktop;
        for (unsigned i = 0; i < 64; i++) {
            NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:NSDate.distantPast
                                                  inMode:NSDefaultRunLoopMode dequeue:YES];
            if (!event) break;
            [NSApp sendEvent:event];
        }
        [NSApp updateWindows];
        unsigned pending = s->pending;
        s->pending = 0;
        return pending;
    }
}
