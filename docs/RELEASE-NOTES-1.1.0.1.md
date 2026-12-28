# Sidestep v1.1.0.1 · More control over when Pip moves and speaks

This Windows hotfix gives you more control over quiet tasks, app rules, and how long Pip stays put. It also fixes stale activity captions and improves recovery from damaged settings. The three new controls keep the previous defaults.

## Three settings to try

- **Rules → Use app rules** lets you pause automatic hiding without deleting your list. Turn it back on to apply your rules to the current app.
- **Harnesses → Work timeout** lets a quiet task keep its working reaction for **5, 15, or 30 minutes** after the last progress event. The default is 5 minutes. Explicit API timeouts still take priority.
- **Accessibility → Dodge pause** keeps Pip still for **700 ms, 2 seconds, or 5 seconds** after you summon or drop your pet. The default is 700 ms.

## Fixes

- Queued captions no longer start a fresh timer when they reappear. Expired or muted messages clear from Settings and tray tips.
- The local API limits Codex and Claude Code captions to known status messages, including events from Codex Desktop. Other sources can still send custom captions.
- Damaged preferences preserve valid opt-outs. Temporary download URL parameters stay off disk.
- Hiding and showing the pet during screenshot selection preserves the capture delay. Cancelling a drag after a monitor change restores a valid home position.
- Keyboard announcements and high-contrast icons are clearer in Settings.

## Download or update

On **v1.1.0**, open **System → Check for updates**. On **v1.0.2–v1.0.4**, use **Tray → Updates → Check for updates**. Select **Update and restart** to confirm. On **v1.0.0 or v1.0.1**, [upgrade manually](https://github.com/knife8435/sidestep/blob/v1.1.0.1/docs/USAGE.md#settings-and-updates).

Choose one Windows x64 download. Both files are unsigned.

- [Online Setup](https://github.com/knife8435/sidestep/releases/download/v1.1.0.1/Sidestep-Setup-win-x64.exe) downloads and verifies the matching app, then installs it for your Windows account.
- [Portable EXE](https://github.com/knife8435/sidestep/releases/download/v1.1.0.1/Sidestep-Portable-win-x64.exe) runs directly from a writable folder. If updating manually, quit Sidestep, replace the EXE under its existing name, and keep the adjacent `data\` folder.

**macOS and Linux X11** remain [source previews](https://github.com/knife8435/sidestep/blob/v1.1.0.1/docs/PLATFORMS.md#build-and-run-the-preview). This revision improves custom placement and foreground detection. No native preview binaries are attached.

[Full changelog](https://github.com/knife8435/sidestep/blob/v1.1.0.1/CHANGELOG.md) · [Compare with v1.1.0](https://github.com/knife8435/sidestep/compare/v1.1.0...v1.1.0.1)
