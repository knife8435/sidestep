# Changelog

## 1.1.1

- Move home with the keyboard and clear stationary pets on hover. The tray explains temporary hiding.
- Check native signal delivery per client, show state-only captions and keep speech bubble colors steady. All three new switches default off.
- Hardened caption privacy, expiry and event ordering. Fixed transparent-frame palette fallback and Follow Sprite contrast. See the [release notes](docs/RELEASE-NOTES-1.1.1.md).

## 1.1.0.1

- **Rules → Use app rules** pauses matching without deleting your saved apps. Rules stay enabled by default.
- **Harnesses → Work timeout** keeps the current reaction for 5, 15 or 30 minutes after the last work event. The default remains 5 minutes. Explicit HTTP lifetimes still take precedence.
- **Accessibility → Dodge pause** keeps the pet still for 700 ms (default), 2 s or 5 s after you bring it home or finish dragging it.
- Queued captions keep their original deadlines. Expired or muted text clears from Settings and tray tips. Codex model events now handle escaped status text.
- The local API limits Codex and Claude Code captions to known messages for each state. Other sources can still provide public status text. Sidestep no longer saves temporary signed download queries to disk.
- Damaged preferences retain valid opt-outs. Screenshot hiding survives a quick Hide/Show, and cancelling a drag after a display change restores a valid home. Improved keyboard announcements and high-contrast icons.
- Shared dock placement now covers custom positions in the macOS and X11 previews. Updated foreground detection, shortcut ordering and checks for real native executables.

## 1.1.0

- Settings now uses a compact sidebar with **Pet**, **Behavior**, **Rules**, **Harnesses**, **Accessibility** and **System**. The live preview shows the active pet, opacity, motion preference and speech-bubble colors. The tray keeps the everyday visibility, mute, Settings and quit controls.
- The default **System** theme uses the Sidestep logo’s palette and follows Windows light and dark mode. **Custom** accepts hex colors, **Follow Sprite** builds a palette from the active pet, and High Contrast takes precedence in every theme. The language selector starts with System and English.
- **Harnesses** adds Temporary, While Active and Always Visible bubble durations. Native Codex permission checks say **Checking permissions…**. New connections include model and tool activity labels. Older connections can add them without changing the original hooks. Prompts, commands and tool output stay out of native messages.
- Delayed local API requests no longer reopen completed sessions. The Done bubble clears after four seconds even if the animation lasts longer.
- Settings keeps valid preferences when a field is malformed and preserves a damaged profile before saving defaults. Keyboard focus, high-contrast colors and the space between the bubble and the pet have been improved.
- Windows **Hide during screenshots** still hides the pet during screenshot selection. The overlays are available to recording and screen sharing when visible.
- The portable Rust core now shares visibility, motion, cadence, preferences, palettes and local event handling across the desktop adapters. [macOS and Linux X11 overlay previews](docs/PLATFORMS.md) are available for development. Windows remains the release target.
- Windows release packaging supports [opt-in Authenticode signing](docs/SIGNING.md). macOS has a placeholder for future signing and notarization.

## 1.0.4

- **Desktop → App rules** hides the pet and its caption while a selected app is in front. Manual Hide and the other visibility settings still apply.
- **Desktop → Accessibility** adds reduced motion, high contrast and an adjustable pet opacity. Reduced motion and high contrast follow Windows by default.
- Speech bubbles use colors from the visible sprite. They use the theme palette if the sprite has no usable color and use the contrast palette whenever high contrast is active.
- Fixed Windows Codex hooks that PowerShell rejected before launching Sidestep. [Reconnect existing hooks](docs/USAGE.md#optional-agent-reactions) with the updated build and review them in Codex.
- Codex now waits for the completion command in both the built-in connection and the optional HTTP preset so a one-shot CLI run can deliver `done` before exiting.

## 1.0.3

- **Desktop → Hide during screenshots** temporarily hides the pet and its caption during Windows screen selection. Your manual visibility choice stays in effect.
- **Desktop → Battery saver** reduces animation and cursor checks while unplugged. Both Desktop options start enabled.
- **Agents → Activity** offers Off, Labels and Bubbles. Bubbles show agent events and optional details from the local API. Labels remain the default.
- **Import → Paste Petdex link** lets you confirm a pet page and import its ZIP directly into your library.
- A new prompt can show the same activity again after its previous label or bubble has faded.
- [Optional Windows presets](adapters/README.md) map Codex, Claude Code, Antigravity, Gemini CLI and Copilot CLI hooks to local events. Aider can send a ready notification. Preview commands before merging them. The local API remains off by default.

## 1.0.2

- Fixed the pet menu closing immediately when holding **Alt** and right-clicking the pet.
- The updater now recognizes four-part hotfix tags such as `v1.0.2.1` as well as standard three-part releases.

## 1.0.1

- **Desktop → Hide in fullscreen** hides the pet and its label during fullscreen games, videos and presentations. Your manual **Hide pet** choice stays in effect.
- Assign global shortcuts to **Show or hide pet** and **Bring pet home**. Both start unassigned. If a shortcut is taken, Sidestep keeps the one that was working.
- **Update and restart** verifies the official GitHub release after confirmation. Portable copies keep the old EXE for recovery. Installed copies use Setup and restart after a verified upgrade.

**Upgrading from 1.0.0** · [Download 1.0.1](https://github.com/knife8435/sidestep/releases/tag/v1.0.1) and [upgrade manually](docs/USAGE.md#settings-and-updates). The new tray action works for future releases.

## 1.0.0

The first public Rust release of Sidestep for Windows x64.

- Meet Pip, a red panda that dodges your cursor and returns to a home you can set with Shift or Alt and a drag.
- Tune movement, size and theme, or bring your own animated sprite pack.
- Preview reactions, connect a coding agent or send a status over the optional local API.
- Run the portable EXE or install it for your Windows account with online Setup.
- Turn on **Run at startup** to bring your pet back when you sign in to Windows.
- Check GitHub for updates and download a verified portable EXE when you choose.

**Getting started** · [Choose a download](https://github.com/knife8435/sidestep/releases/tag/v1.0.0) and [check its SHA-256](docs/USAGE.md) before opening it. The downloads are unsigned. Click the tray icon for settings.
