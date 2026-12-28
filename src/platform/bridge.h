#ifndef SIDESTEP_DESKTOP_BRIDGE_H
#define SIDESTEP_DESKTOP_BRIDGE_H
#include <stdint.h>
#include <stddef.h>

typedef struct { int32_t x, y, width, height; } sd_rect;
// All functions run on the thread that opens the desktop connection. Pixel
// bytes belong to the caller for the duration of sd_draw only.
void *sd_open(void);
void sd_close(void *desktop);
void *sd_overlay(void *desktop, const char *title);
void sd_destroy_overlay(void *desktop, void *overlay);
int sd_draw(void *desktop, void *overlay, const uint8_t *bgra,
            int width, int height, sd_rect rect, int sharp, uint8_t alpha);
void sd_hide(void *desktop, void *overlay);
void sd_interactive(void *desktop, void *overlay, int interactive);
void sd_release_pointer(void *desktop, void *overlay);
// Optional zero-filled buffer. Return whole NUL-terminated UTF-8 names
// (executable leaf, then optional macOS bundle leaf and identifier).
int sd_foreground(void *desktop, int fullscreen, char *executable, size_t capacity);
int sd_capturing(void *desktop);
int sd_on_battery(void *desktop);
int sd_accessibility(void *desktop);
int sd_set_hotkey(void *desktop, unsigned slot, unsigned key, unsigned mods);
void sd_tray_tip(void *desktop, const char *detail);
void sd_refresh_tray(void *desktop);
#ifdef __APPLE__
void sd_set_tray_status(void *desktop, const char *label);
#endif
void sd_set_tray_labels(void *desktop, const char *toggle, const char *summon, const char *quit);
int sd_desktop_rect(void *desktop, sd_rect *rect);
int sd_pointer(void *desktop, int *x, int *y);
// Summon supersedes earlier toggles. A subsequent Hide must still take
// effect when multiple events arrive before the next frame.
static inline unsigned sd_shortcut(unsigned pending, unsigned slot) {
    return slot == 0 ? pending ^ 1U : (pending & ~1U) | 2U;
}
// Drain queued events (1 toggle after last summon, 2 summon, 4 quit).
unsigned sd_pump(void *desktop);
#endif
