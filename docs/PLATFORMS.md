# Desktop platforms

Windows x64 is the supported desktop release. The macOS and Linux binaries are **time-limited overlay previews**. They show one bundled Pip icon and exercise shared motion, visibility, cadence, preferences and local events. They do not install anything, write preferences, or change any client profile. With a source ZIP, extract it and go straight to [Build and run the preview](#build-and-run-the-preview).

**Use the v1.1.1 source for preview builds.** The previously published v1.1.0 Linux tarball contains a simulation script. Build from the updated source or use a matching manual workflow artifact. Run `file ./Sidestep` before launching a bundle. Expect a Mach-O executable on macOS or ELF executable on Linux.

## Try an unsigned test bundle

The [Native preview builds](https://github.com/knife8435/sidestep/actions/workflows/native-previews.yml) workflow creates test downloads only for a manual **Run workflow** on a branch containing these changes. Each successful platform job retains its own artifact for seven days. Push and pull request checks run the build and tests without uploading binaries.

1. Open the manual run for the intended revision. In **Artifacts**, download `unsigned-sidestep-preview-<OS>-<architecture>` for the matching machine. `X64` means x86-64 and `ARM64` means AArch64. If the architecture or Linux runtime libraries differ, build from source on the test machine.
2. Extract the outer ZIP to a new directory. In a terminal in that directory, verify the archive checksum, extract it and check the executable format. These commands assume just one bundle in the directory.

```sh
if command -v shasum >/dev/null; then
  shasum -a 256 -c Sidestep-preview-*.tar.gz.sha256
else
  sha256sum -c Sidestep-preview-*.tar.gz.sha256
fi &&
  tar -xzf Sidestep-preview-*.tar.gz &&
  cd Sidestep-preview-*/ &&
  file ./Sidestep
```

The archive includes the executable, license and this checklist in `docs/PLATFORMS.md`. The checksum checks for transfer errors. These artifacts have no production signing or notarization. If macOS blocks a downloaded binary, keep its security protections enabled and build locally from the reviewed source. For a verified bundle set `app=./Sidestep` in the extracted directory and run `"$app" --overlay-probe --seconds 30`.

## Build and run the preview

Use a graphical session on the target machine and start in the source directory containing `Cargo.toml`. Use stable Rust and Cargo with the native toolchain for that machine. To try an existing binary, skip the build steps and substitute its path for `target/release/Sidestep`.

- **macOS** needs Xcode Command Line Tools. Check `xcrun --find clang`. The build links AppKit, CoreGraphics, Carbon and IOKit for Apple silicon or Intel. These developer builds are unsigned unless separately [signed and notarized](SIGNING.md).
- **Linux** needs a C compiler, archiver and the X11, XRender, XFixes, Xext and XRandR development libraries. The Debian/Ubuntu packages are `build-essential libx11-dev libxrender-dev libxfixes-dev libxext-dev libxrandr-dev`. Check `echo "$XDG_SESSION_TYPE $DISPLAY"`. Use a composited X11 session with a 32-bit ARGB visual and XFixes 2 or newer for the first test. A pure Wayland session cannot open the X11 overlay.

```sh
cargo build --locked --release
cargo clippy --locked --lib --bin Sidestep -- -D warnings
cargo test --locked --release --lib --bin Sidestep -- --test-threads=1
app=target/release/Sidestep
file "$app"
"$app" --help
"$app" --overlay-probe --seconds 30
```

Expect Pip near the lower right of the primary display. The process exits automatically after 15 seconds by default. The time limit accepts 1–3600 seconds. Use a temporary directory to try preferences. The examples below write only to a new directory. The preview reads it once at launch.

```sh
trial=$(mktemp -d) &&
cat > "$trial/preferences.json" <<'JSON'
{
  "Primary": {"Dock": 2, "CustomX": 0.25, "CustomY": 0.25},
  "ToggleHotkey": "Ctrl+Alt+J",
  "SummonHotkey": "Ctrl+Alt+K",
  "SummonPauseMs": 2000,
  "AppRulesEnabled": true,
  "AppHideRules": ["TextEdit.app", "xterm"],
  "WorkTimeoutMinutes": 5,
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
SIDESTEP_DATA_DIR="$trial" "$app" --overlay-probe --seconds 600 --listen
```

### Three settings to vary

Edit only the trial file and relaunch each time. On Windows use the corresponding Settings control. The first value in each row is the default.

| Windows Settings | JSON key | Choices and expected behavior |
| --- | --- | --- |
| Rules → Use app rules | `AppRulesEnabled` | `true`, `false`. Turning it off keeps the saved names and stops rule-based hiding. Fullscreen and screenshot suppression still apply. |
| Accessibility → Dodge pause | `SummonPauseMs` | `700`, `2000`, `5000`. Summon holds the pet at home for this many milliseconds. Windows also pauses after a drag. |
| Harnesses → Work timeout | `WorkTimeoutMinutes` | `5`, `15`, `30`. Each new work event renews its activity lifetime. Explicit HTTP `ttl_seconds`, approvals, terminal events and the short Temporary caption keep their own timers. |

### Additional source-build controls

All three switches start off and are read at launch by both previews. Set one key at a time in the temporary profile.

| Windows Settings | JSON key | Preview behavior when enabled |
| --- | --- | --- |
| Accessibility → Clear on hover | `ClearOnHover` | With `ReducedMotion` set to `On` or `Primary.Dodge` set to `false`, move the pointer over Pip. Expect Pip to disappear, then return 8 units beyond the square or when pointer input is lost. |
| Harnesses → State only | `StateOnlyCaptions` | The macOS status tooltip shows only the action. X11 computes the same label without a tray. |
| Harnesses → Steady colors | `SteadyBubbleColors` | Both previews accept the setting. Only Windows renders bubbles and samples their colors. |

Windows also supports **Pet → Move home**. Both previews restore its saved custom position on their primary work area. Only Windows receives native hook signals and shows delivery in the Harnesses footer.

### Synthetic events

Omit `--listen` to keep the preview API off. In a second terminal, while the listener is running, send synthetic events to the trial port. POST should return `{"ok":true}` when queued. GET should return 404. Other local programs can post while the listener is enabled. Keep prompts, commands, paths and real session details out of the test.

```sh
for source in codex claude; do
  for state in working thinking running reading editing searching reviewing needs_approval interrupted error done idle; do
    curl -fsS -H 'Content-Type: application/json' \
      --data "{\"source\":\"$source\",\"state\":\"$state\",\"session\":\"test\"}" \
      http://127.0.0.1:48321/state
    sleep 2
  done
done
curl -sS -i http://127.0.0.1:48321/state
curl -fsS -H 'Content-Type: application/json' \
  --data '{"source":"codex","state":"working","ttl_seconds":3}' \
  http://127.0.0.1:48321/state
```

The macOS status item tooltip should return to Sidestep three seconds after the last POST. Linux has no tooltip. Both previews lack native hook commands and desktop speech bubbles. Source builds exercise simulated Codex payloads and activity timing with `cargo test --locked --release --lib -- --test-threads=1 codex:: activity::`. Use the [Windows checks](#windows-only-follow-up) for native delivery.

## Platform differences

| Capability | macOS | Linux X11 |
| --- | --- | --- |
| Overlay | Transparent floating AppKit window, click-through, primary screen visible frame | Composited ARGB window, empty XFixes input shape, primary XRandR monitor when available |
| Fullscreen | Frontmost app's leading normal on-screen window against active display bounds, excluding Finder and desktop services | EWMH fullscreen state or client geometry covering a monitor, excluding desktop and dock windows |
| App rules | Executable name, bundle filename or bundle ID, case-insensitive, optional `.app` suffix | Exact case-sensitive executable leaf from local `/proc`, requiring matching `WM_CLIENT_MACHINE` and `_NET_WM_PID` |
| Screenshot awareness | Best effort while Apple's separate screenshot utility is frontmost | No reliable desktop-wide selector signal. No separate screenshot detection |
| Power | IOKit power source | Discharging system battery in sysfs, excluding peripheral batteries |
| Accessibility | NSWorkspace Reduce Motion and Increase Contrast | Explicit preferences only |
| Hotkeys | Carbon global shortcuts. Alt maps to Option. Letter keys use physical ANSI positions | XGrabKey with lock modifiers ignored. Alt assumes Mod1 |
| Tray | Status item with Show or hide pet, a read-only pet name or temporary hide reason, Summon Pip and Quit | No tray integration |

The focused fullscreen app can hide Pip even on another display. Unavailable process metadata leaves app rules inactive. Without XRandR 1.5 monitor data, X11 uses the root rectangle, which can include gaps in staggered layouts. X11 monitor bounds can include panels. Both previews honor a saved custom center on the primary display. Dragging and selecting a saved monitor remain Windows features.

Both previews honor reduced motion and opacity. System high contrast takes precedence in shared preference resolution. Status menus use the platform's own rendering. There is no custom Settings window, palette editor, pet importer, full animation set, native hook installer, autostart management or updater in either preview. Neither applies capture exclusion. A recording of a whole display can include the visible pet. A single-app share may omit separate overlay windows by design.

### Wayland and XWayland

An XWayland run is an X11 compatibility check. It can miss native Wayland focus changes, other apps' executable names, global pointer positions and global shortcuts. Some compositors cannot provide the ARGB/compositing features required by this probe. A missing display or compositor should produce a clear error and exit. Layer-shell could support a non-focusable overlay on compatible compositors. It does not expose global focus and is unavailable on some desktops, including standard GNOME Mutter. A native Wayland backend and portal-based shortcuts are still open.

## Live test checklist

Record the OS version, CPU architecture, session type, display arrangement and scaling, which checks passed, and the shortest sequence that reproduces a failure. Include only synthetic events in screenshots and logs.

### Both preview binaries

- [ ] Start with the 30-second test. Check transparency, a stationary pet above newly raised windows, and clicks passing through to a harmless underlying control. Move the pointer toward Pip, then away. Verify dodge, return, no black rectangle, and clean timeout.
- [ ] Run with the trial preferences. Hold Ctrl+Alt+J and check for one toggle per press. Keep the pointer at home and press Ctrl+Alt+K. Expect two seconds before dodging resumes. Repeat at 700 and 5000 ms. Try duplicate shortcuts and check for one conflict message. Exit and relaunch to verify shortcut release.
- [ ] Focus the rule target in a normal window. Switch away and back. Repeat with `AppRulesEnabled` false, then true. Check fullscreen on each monitor and confirm a desktop or panel alone leaves Pip visible. Hide during suppression, leave fullscreen and check Pip stays hidden. Show while still fullscreen and check for flashes.
- [ ] Try `Primary.Dock` values 0, 1 and 2 for bottom left, center and right. Expect an 8-unit bottom gap and 24-unit side inset when space permits. At 3, the sample puts the center one quarter across and down. Try `CustomX` and `CustomY` of 0 and 1. The full sprite should stay inside the available bounds. Units are AppKit points or X11 pixels.
- [ ] Try a second display above or left of the primary one, mixed scaling and a primary-display switch. Verify the pet stays on a real display. Check for unexpected movement after reconnecting a monitor.
- [ ] In the temporary file, set `ReducedMotion` to `On`, then restart. Pip should remain still. Try `PetOpacity` of 0, 35 and 100. The first two should draw at 35%. On a laptop, check battery and AC transitions during movement.
- [ ] Record or share a whole display containing only test content. Confirm Pip remains visible when no hide condition applies. Test screenshot selection, cancellation and saving separately, including a rapid second attempt. Record which desktop utility was active.
- [ ] Run the [synthetic events](#synthetic-events). Quit or let the probe time out. Check the listener closes and the port can be reused. On Linux use the core timing tests for work expiry since there is no visible status.
- [ ] Try `Theme` values `System`, `Light`, `Dark`, `Custom` and `Follow Sprite` across launches. Expect the same native overlay. Mark Settings, bubble rendering and real client hooks as unavailable on both previews.

### macOS

- [ ] Check the status menu while an app rule and fullscreen overlap. Fullscreen takes precedence. Leaving fullscreen should reveal the rule, and switching away should restore the pet name. Manual hiding should keep the name and survive both transitions.

- [ ] First run without granting new permissions. Note any Gatekeeper, Accessibility or Screen Recording prompt and whether foreground and fullscreen checks work with the current permissions. The probe reads window metadata. Keep existing privacy settings intact.
- [ ] Test Spaces, native fullscreen, a borderless window and a normal window above a fullscreen window from the same app. Check Finder and Dock. Test `TextEdit.app` and `com.apple.TextEdit` separately with a blank document.
- [ ] Check Show or hide pet, Summon Pip and Quit in the status item. Check the tooltip updates during synthetic events and loses its activity text while hidden. With While Active, repeat the last POST without `ttl_seconds`. Expect expiry after five minutes of silence. At 15 or 30 minutes it should still be present at minute six. Check Reduce Motion and Increase Contrast in an isolated account.
- [ ] Check Shift+Command+4 and Shift+Command+5 separately. Some capture tools do not become the frontmost application. Report any missed suppression or delayed restoration.

### Linux

- [ ] On X11, record the desktop, window manager and compositor. Use a local xterm to compare `xterm` with `XTerm`. Try a dock, minimized client, fullscreen and a borderless window. If the rule misses, inspect the test window with `xprop WM_CLIENT_MACHINE _NET_WM_PID _NET_WM_WINDOW_TYPE`. Missing local metadata or denied `/proc` access should leave the rule inactive. Keep existing permissions.
- [ ] Test with Caps Lock and Num Lock, a shortcut already in use and a second launch after timeout. Check that no tray icon is expected. Screenshot selection can still trigger ordinary fullscreen hiding. Separate screenshot detection is unavailable.
- [ ] Repeat in a Wayland session and record whether XWayland is active. Test an X11 client and a native Wayland client separately. Note differences in focus, overlay stacking, pointer movement and hotkeys. With no X server, expect a short diagnostic and a nonzero exit.

### Windows-only follow-up

- [ ] Focus **Move home** while dodging and while hidden. Test arrows and Shift+arrow, then restart and summon Pip. With **Clear on hover** active and motion reduced, check pointer jitter, modifier dragging and caption expiry while clear.
- [ ] Inspect the tray reason during overlapping hide conditions. Focus a connection before and after a synthetic native signal and after restarting. Switch **State only** mid-event and check the original deadline. Try **Steady colors** on a multicolor animation, switch pets and enable high contrast. Compare the bubble and preview swatches.

- [ ] Build with `cargo build --locked --release` and run only the trial copy on an [isolated Windows desktop](BUILDING.md#compile-and-run). Check Show/Hide, the read-only Current pet name, Mute/Unmute, Open settings and Quit. Compare each change with Settings. Try Alt + right-click, a conflicting shortcut and rebinding. Quit with a test request open, then restart and check the same port and shortcuts.
- [ ] Exercise the [three controls](#three-settings-to-vary) with mouse and keyboard. Toggle rules live while keeping the saved list. Check each pause after Summon and after Shift/Alt drag. Restart and verify saved choices. Try a disposable v1.0.x profile, then a truncated or read-only copy. Check defaults, recovery backup or retry warning as appropriate.
- [ ] Drag Pip to each monitor, including one with a negative origin. Check mixed DPI, click-through, app rules, fullscreen games and borderless windows. Use the manual **Show or hide pet** shortcut while fullscreen and verify the pet stays hidden after switching away. Check AC and battery transitions.
- [ ] Record a whole display and try a live screen share. With the pet visible, use Print Screen and Win+Shift+S. Cancel, save, then repeat quickly. Both layers should return after selection unless another hide condition applies.
- [ ] Test System, Light, Dark, Custom and Follow Sprite with two pets. Check custom hex entry, reset, contrast and preview changes. Try OS high contrast, reduced motion and 35–100% opacity. Check Tab, Shift+Tab, arrows, Narrator or NVDA announcements and text at 100–200% scaling.
- [ ] Select Bubbles and keep Local API off. From the source directory send the synthetic native signals below in PowerShell. Watch for Working, Running a command, Done and the Claude Code approval label. A sender can exit successfully without a receiver.

```powershell
$app = Join-Path $trial.FullName 'Sidestep.exe'
& $app --signal codex working
Start-Sleep -Seconds 7
'{"hook_event_name":"PreToolUse","tool_name":"Bash"}' | & $app --codex-event
Start-Sleep -Seconds 2
& $app --signal codex done
Start-Sleep -Seconds 5
& $app --signal claude waiting
Start-Sleep -Seconds 19
& $app --signal claude idle
```

- [ ] Check Temporary fades at 5.5 s for work, 18 s for approval and 4 s for Done. In While Active, renew a work event just before the timeout, check it outlives the original deadline, then interrupt it. Always Visible should return to Idle. Confirm hiding suppresses every mode. Separately enable [Local API](USAGE.md#send-a-local-event), try a three-second POST and disable it again.
- [ ] In disposable client profiles, test the [Codex and Claude Code connections](USAGE.md#optional-agent-reactions) separately. Try automatic and manual approval, interruption, completion and the Codex tool stages. **Checking permissions…** does not imply a decision is pending. Confirm only generic labels appear and no prompts, paths or command text are logged. A successful `curl` request alone does not verify native hooks.
- [ ] In a disposable VM, check portable and installed upgrades, cancellation, restart, saved settings, shortcuts and uninstall. Verify production signatures and published downloads separately when available.

## Automated coverage

[Native preview CI](../.github/workflows/native-previews.yml) is configured to build both targets and run Clippy, the core tests and the preview scheduling tests. On Linux it also creates an isolated Xvfb display with a compositor and checks foreground metadata, shell exclusions, click-through input shape, shortcut conflicts and cleanup before running a short overlay probe. Never run the X11 fixture against a user's desktop. Windows-host mock results do not establish native compilation, rendering or permissions behavior.
