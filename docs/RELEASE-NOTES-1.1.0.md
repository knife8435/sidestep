# Sidestep 1.1.0

Sidestep 1.1.0 refreshes the Settings experience around a compact sidebar, a live pet preview and a calmer palette that follows the Sidestep logo by default.

## Highlights

- Six Settings sections keep the redesigned workflow together: **Pet**, **Behavior**, **Rules**, **Harnesses**, **Accessibility** and **System**.
- The live preview reflects the active pet, opacity, reduced motion and speech-bubble palette while settings change.
- **System**, **Dark**, **Light**, **Custom** and **Follow Sprite** themes are available. Windows High Contrast takes precedence for readable controls.
- Speech bubbles support **Temporary**, **While Active** and **Always Visible** durations. Temporary remains the migration-safe default.
- Native Codex hooks add fixed labels for model requests, shell commands, file reads, file edits, web searches, tool results and request failures. No Node.js process or HTTP listener is required.
- Native Codex messages never display prompts, command text, paths, tool output or reasoning. Permission checks use **Checking permissions…** because automatic review can resolve them without a user decision.
- Screenshot awareness still hides the pet during active selection tools. The pet remains available to whole-display recording and screen sharing whenever no hide rule applies.
- Configuration recovery, stale event handling, shutdown, hotkey cleanup, fullscreen checks and cross-platform preview transports were hardened.

## Downloads

The Windows release assets are:

- `Sidestep-Portable-win-x64.exe`
- `Sidestep-Setup-win-x64.exe`

Windows x64 is the supported desktop release. macOS and Linux X11 are unsigned development previews built by the [native preview workflow](../.github/workflows/native-previews.yml). They exercise the shared overlay, motion, visibility, cadence and local event code. They do not include the Windows Settings window, native hook installer, updater or production signing. See [PLATFORMS.md](PLATFORMS.md) for build commands and the live test checklist.

## Verification

The Windows candidate passed the locked release build, formatting, Clippy, serial core and application tests, package verification, mock signing checks and mock update checks. The native macOS and Linux binaries require their own runner or target machine. Their runtime behavior, permissions, screen recording and compositor integration remain live checks.

## Upgrade notes

The new `BubbleDuration` preference defaults to `Temporary` when an older preferences file is loaded. Existing Codex and Claude Code connections continue to work. Existing Codex connections can add the extra activity hooks from **Harnesses → Add more activity labels**.
