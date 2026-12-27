# Desktop platforms

Windows x64 is the supported desktop release. The macOS and Linux binaries are **time-limited overlay previews**. They show one bundled Pip icon and exercise shared motion, visibility, cadence, preferences and local events. They do not install anything, write preferences, or change any client profile. With a source ZIP, extract it and go straight to [Build and run the preview](#build-and-run-the-preview).

## Try an unsigned test bundle

The [Native preview builds](https://github.com/knife8435/sidestep/actions/workflows/native-previews.yml) workflow creates test downloads only for a manual **Run workflow** on a branch containing these changes. Each successful platform job retains its own artifact for seven days. Push and pull request checks run the build and tests without uploading binaries.

1. Open the manual run for the intended revision. In **Artifacts**, download `unsigned-sidestep-preview-<OS>-<architecture>` for the matching machine. `X64` means x86-64 and `ARM64` means AArch64. If the architecture or Linux runtime libraries differ, build from source on the test machine.
2. Extract the outer ZIP to a new directory. In a terminal in that directory, verify the archive checksum, extract it and run the probe. These commands assume just one bundle in the directory.

```sh
if command -v shasum >/dev/null; then
  shasum -a 256 -c Sidestep-preview-*.tar.gz.sha256
else
  sha256sum -c Sidestep-preview-*.tar.gz.sha256
fi &&
  tar -xzf Sidestep-preview-*.tar.gz &&
  cd Sidestep-preview-*/ &&
  ./Sidestep --overlay-probe --seconds 30
```

The archive includes the executable, license and this checklist in `docs/PLATFORMS.md`. The checksum checks for transfer errors. These artifacts have no production signing or notarization. If macOS blocks a downloaded binary, keep its security protections enabled and build locally from the reviewed source. For the examples below use `./Sidestep` inside the extracted directory.

## Build and run the preview

Use a graphical session on the target machine and start in the source directory containing `Cargo.toml`. Use stable Rust and Cargo with the native toolchain for that machine. To try an existing binary, skip the build steps and substitute its path for `target/release/Sidestep`.

- **macOS** needs Xcode Command Line Tools. Check `xcrun --find clang`. The build links AppKit, CoreGraphics, Carbon and IOKit for Apple silicon or Intel. These developer builds are unsigned unless separately [signed and notarized](SIGNING.md).
- **Linux** needs a C compiler, archiver and the X11, XRender, XFixes and XRandR development libraries. The Debian/Ubuntu packages are `build-essential libx11-dev libxrender-dev libxfixes-dev libxrandr-dev`. Check `echo "$XDG_SESSION_TYPE $DISPLAY"`. Use a composited X11 session with a 32-bit ARGB visual and XFixes 2 or newer for the first test. A pure Wayland session cannot open the X11 overlay.

```sh
cargo build --locked --release
cargo test --locked --release --lib --bin Sidestep -- --test-threads=1
target/release/Sidestep --help
target/release/Sidestep --overlay-probe --seconds 30
```

Expect Pip near the lower right of the primary display. The process exits automatically after 15 seconds by default. The time limit accepts 1–3600 seconds. Use a temporary directory to try preferences. The examples below write only to a new directory. The preview reads it once at launch.

```sh
trial=$(mktemp -d)
cat > "$trial/preferences.json" <<'JSON'
{
  "ToggleHotkey": "Ctrl+Alt+J",
  "SummonHotkey": "Ctrl+Alt+K",
  "AppHideRules": ["TextEdit.app", "xterm"],
  "AutoHide": true,
  "HideDuringCapture": true,
  "ReducedMotion": "System",
  "HighContrast": "System",
  "BatterySaver": true,
  "PetOpacity": 75,
  "ShowActivity": true,
  "SpeechBubbles": true,
  "BubbleDuration": "While Active",
  "LocalApiPort": 48321
}
JSON
SIDESTEP_DATA_DIR="$trial" target/release/Sidestep --overlay-probe --seconds 180 --listen
```

Omit `--listen` to keep the local API off. In a second terminal, while the optional listener is running, send synthetic events to your chosen port. A POST should return `{"ok":true}`. A GET should return 404. Use only test data. Do not include prompts, commands, client files or real session details.

```sh
for source in codex claude; do
  for state in working thinking running reading editing searching reviewing needs_approval interrupted error done idle; do
    curl -fsS -H 'Content-Type: application/json' \
      --data "{\"source\":\"$source\",\"state\":\"$state\",\"session\":\"test\"}" \
      http://127.0.0.1:48321/state
    sleep 2
  done
done
```

The macOS status item tooltip uses the localized activity label and suppresses it when Pip is hidden. The Linux preview accepts events without displaying a tooltip. Neither preview installs Codex or Claude Code hooks or renders desktop speech bubbles. This check exercises the event contract only. See [live checks](#live-test-checklist) for the additional Windows checks.

## Platform differences

| Capability | macOS | Linux X11 |
| --- | --- | --- |
| Overlay | Transparent floating AppKit window, click-through, primary screen visible frame | Composited ARGB window, empty XFixes input shape, primary XRandR monitor when available |
| Fullscreen | Frontmost app's leading normal on-screen window against active display bounds, excluding Finder and desktop services | EWMH fullscreen state or client geometry covering a monitor, excluding desktop and dock windows |
| App rules | Frontmost executable name, case-insensitive, optional `.app` suffix | Exact case-sensitive executable leaf from local `/proc`, requiring matching `WM_CLIENT_MACHINE` and `_NET_WM_PID` |
| Screenshot awareness | Best effort while Apple's separate screenshot utility is frontmost | No reliable desktop-wide selector signal. No separate screenshot detection |
| Power | IOKit power source | Discharging system battery in sysfs, excluding peripheral batteries |
| Accessibility | NSWorkspace Reduce Motion and Increase Contrast | Explicit preferences only |
| Hotkeys | Carbon global shortcuts. Alt maps to Option. Letter keys use physical ANSI positions | XGrabKey with lock modifiers ignored. Alt assumes Mod1 |
| Tray | Status item with Show / Hide, Summon Pip and Quit | No tray integration |

The focused fullscreen app can hide Pip even on another display. Unavailable process metadata leaves app rules inactive. An app's displayed name can differ from its executable. Try the actual executable leaf if a rule misses. Without XRandR 1.5 monitor data, X11 uses the root rectangle, which can include gaps in staggered layouts. Pip follows one home position. Multi-monitor dragging and saved custom positioning are Windows features.

Both previews honor reduced motion and opacity. System high contrast takes precedence in shared preference resolution. Status menus use the platform's own rendering. There is no custom Settings window, palette editor, pet importer, full animation set, native hook installer, autostart management or updater in either preview. Neither applies capture exclusion. A recording of a whole display can include the visible pet. A single-app share may omit separate overlay windows by design.

### Wayland and XWayland

An XWayland run is an X11 compatibility check. It can miss native Wayland focus changes, other apps' executable names, global pointer positions and global shortcuts. Some compositors cannot provide the ARGB/compositing features required by this probe. A missing display or compositor should produce a clear error and exit. Layer-shell could support a non-focusable overlay on compatible compositors. It does not expose global focus and is unavailable on some desktops, including standard GNOME Mutter. A native Wayland backend and portal-based shortcuts are still open.

## Live test checklist

Record the OS version, CPU architecture, session type, display arrangement and scaling, which checks passed, and the shortest sequence that reproduces a failure. Include only synthetic events in screenshots and logs.

### Both preview binaries

- [ ] Start with the 30-second test. Check transparency, a stationary pet above newly raised windows, and clicks passing through to a harmless underlying control. Move the pointer toward Pip, then away. Verify dodge, return, no black rectangle, and clean timeout.
- [ ] Run with the temporary preferences. Tap and hold Ctrl+Alt+J. Each physical press should toggle once. Ctrl+Alt+K should summon Pip and hold it at home for about 700 ms. Try duplicate shortcuts and check for a single conflict message. Exit and run again to verify shortcut release.
- [ ] Focus the example rule target, then an unrelated app. Enter and leave fullscreen on each monitor. Manually hide while suppressed and verify Pip stays hidden afterwards. Show while still fullscreen and verify there is no visible flash. A desktop or panel alone should leave Pip visible.
- [ ] Try a second display above or left of the primary one, mixed scaling and a primary-display switch. Verify the pet stays on a real display. Check for unexpected movement after reconnecting a monitor.
- [ ] In the temporary file, set `ReducedMotion` to `On`, then restart. Pip should remain still. Try `PetOpacity` of 0, 35 and 100. The first two should draw at 35%. On a laptop, check battery and AC transitions during movement.
- [ ] Record or share a whole display containing only test content. Confirm Pip remains visible when no hide condition applies. Test screenshot selection, cancellation and saving separately, including a rapid second attempt. Record which desktop utility was active.
- [ ] Test the optional local events above, then quit. Check that the listener closes and the same port can be reused on the next run.
- [ ] With the listener running, repeat the test with `Theme` set to `Custom` and `Follow Sprite` in separate launches. Expect a normal startup and the same native overlay. Theme editing, speech-bubble rendering and native Codex or Claude Code connections are Windows-only. Mark those checks as unavailable on both previews.

### macOS

- [ ] First run without granting new permissions. Note any Gatekeeper, Accessibility or Screen Recording prompt and whether foreground and fullscreen checks work with the current permissions. The probe reads window metadata, not screen pixels. Keep existing privacy settings intact.
- [ ] Test Spaces, a native fullscreen transition, a borderless window, and a normal window in front of a fullscreen window from the same app. Check the Finder desktop and Dock. Verify the TextEdit rule with a blank document.
- [ ] Check Show / Hide, Summon Pip and Quit in the status item. Verify the tooltip updates during synthetic events, expires after completion and clears while hidden. Check the available Reduce Motion and Increase Contrast settings in an isolated test account.
- [ ] Check Shift+Command+4 and Shift+Command+5 separately. Some capture tools do not become the frontmost application. Report any missed suppression or delayed restoration.

### Linux

- [ ] On X11, record the desktop, window manager and compositor. Try a local xterm, a dock, fullscreen and a borderless window. If the rule misses, inspect the test window with `xprop WM_CLIENT_MACHINE _NET_WM_PID _NET_WM_WINDOW_TYPE`. A missing or foreign hostname should disable the rule for that client.
- [ ] Test with Caps Lock and Num Lock, a shortcut already in use and a second launch after timeout. Check that no tray icon is expected. Screenshot selection can still trigger ordinary fullscreen hiding. Separate screenshot detection is unavailable.
- [ ] Repeat in a Wayland session and record whether XWayland is active. Test an X11 client and a native Wayland client separately. Note differences in focus, overlay stacking, pointer movement and hotkeys. With no X server, expect a short diagnostic and a nonzero exit.

### Windows-only follow-up

- [ ] On an [isolated Windows desktop](BUILDING.md#compile-and-run), try all five tray entries, Alt + right-click, a conflicting shortcut and rebinding. Quit with a test request open, then restart and check the same port and shortcuts.
- [ ] Drag Pip to each monitor, including one with a negative origin. Check mixed DPI, click-through, app rules, fullscreen games and borderless windows. Toggle Hide during fullscreen and verify the pet stays hidden after switching away. Check AC and battery transitions.
- [ ] Record a whole display and try a live screen share. With the pet visible, use Print Screen and Win+Shift+S. Cancel, save, then repeat quickly. Both layers should return after selection unless another hide condition applies.
- [ ] Test System, Light, Dark, Custom and Follow Sprite with two pets. Try OS high contrast and reduced motion. Check all bubble durations, keyboard navigation, focus announcements with Narrator or NVDA, and text at different scales.
- [ ] In disposable client profiles, test the [Codex and Claude Code connections](USAGE.md#optional-agent-reactions) separately. Try automatic and manual approval, interruption, completion and the Codex tool stages. **Checking permissions…** does not imply a decision is pending. Confirm only generic labels appear and no prompts, paths or command text are logged. A successful `curl` request alone does not verify native hooks.
- [ ] In a disposable VM, check portable and installed upgrades, cancellation, restart, saved settings, shortcuts and uninstall. Verify production signatures and published downloads separately when available.

## Automated coverage

[Native preview CI](../.github/workflows/native-previews.yml) is configured to build both targets and run Clippy, the core tests and the preview scheduling tests. On Linux it also creates an isolated Xvfb display with a compositor and checks foreground metadata, shell exclusions, click-through input shape, shortcut conflicts and cleanup before running a short overlay probe. Never run the X11 fixture against a user's desktop. Windows-host mock results do not establish native compilation, rendering or permissions behavior.
