<p align="center">
  <img src="assets/branding/logo.png" width="104" height="104" alt="Pip, a red panda in a mint scarf">
</p>

<h1 align="center">Sidestep</h1>

<p align="center">A calm desktop companion with a sense of personal space.</p>

<p align="center">
  <a href="https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Setup-win-x64.exe"><strong>Online Setup</strong></a> ·
  <a href="https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Portable-win-x64.exe"><strong>Portable EXE</strong></a> ·
  <a href="docs/USAGE.md">User guide</a> ·
  <a href="docs/PETS.md">Make a pet</a> ·
  <a href="docs/BUILDING.md">Build from source</a>
</p>

Meet Pip. Move your pointer near this little red panda and Pip scoots aside. Once the coast is clear, Pip heads home. Clicks pass through to your desktop, even when the pet is sitting over another window.

Sidestep runs offline. Connect a coding tool if you want Pip to react when work starts, permissions are checked or a task finishes.

> **New in v1.1.0 · The Overhaul** · A compact sidebar, live pet preview, logo-colored System theme, sharper speech bubbles, richer Codex activity labels and three bubble duration modes.

<p align="center">
  <img src="docs/images/pet.png" width="49%" alt="Sidestep v1.1.0 Pet settings with the live Pip preview">
  <img src="docs/images/agents.png" width="49%" alt="Sidestep v1.1.0 Harnesses settings with activity and bubble preview">
</p>

## The redesigned v1.1.0 UI

Settings is organized into **Pet**, **Behavior**, **Rules**, **Harnesses**, **Accessibility** and **System**. The live preview shows the active pet, opacity, motion preference and speech-bubble palette while you make changes.

The default **System** theme follows the Sidestep logo colors and Windows appearance. **Light**, **Dark**, **Custom** and **Follow Sprite** themes are also available. High Contrast takes precedence so controls and labels remain readable.

Speech bubbles use crisp high-DPI text rendering, balanced padding and strong contrast. **Bubble Duration** offers **Temporary**, **While Active** and **Always Visible**.

## Get started on Windows x64

Choose one download. Both include Pip, the image decoder and built-in agent connections.

| Download | How to use it |
| --- | --- |
| [Online Setup](https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Setup-win-x64.exe) | Setup downloads and verifies the matching Portable EXE, then installs Sidestep for your Windows account. |
| [Portable EXE](https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Portable-win-x64.exe) | Put the file in a writable folder and run it. Settings and pets stay in the adjacent `data\\` folder. |

Hold **Shift** or **Alt** and drag Pip to set a new home. Click the tray icon to open Settings.

## Make it yours

- **Pet** · Adjust size, set a home, or import an animated GIF, WebP, PNG sequence or [custom sprite pack](docs/PETS.md).
- **Behavior** · Tune cursor dodge, return delay, battery saver and global shortcuts.
- **Rules** · Hide Pip while selected apps are in front.
- **Accessibility** · Adjust opacity, reduced motion and high contrast.
- **System** · Follow Windows, choose a theme, enter custom colors or use **Follow Sprite**.
- **Harnesses** · Connect Codex, Claude Code or Antigravity and choose how activity appears.

## Native Codex activity

Native Codex labels cover model requests, shell commands, file reads, file edits, web searches, tool results and failures. They use fixed generic labels and never display or log prompts, command contents, file paths, tool output or reasoning details.

The native integration works without Node.js and without enabling the optional HTTP API. Existing Codex and Claude Code hooks remain compatible.

Screenshot selection temporarily hides Pip. Normal screen sharing and whole-display recording keep Pip visible whenever no other hide rule applies. Sidestep does not use capture-exclusion flags.

## macOS and Linux previews

The macOS and Linux X11 builds are unsigned development previews that exercise the shared overlay, motion, visibility, cadence and local event code. They do not include the Windows Settings window, native hook installer or updater.

See [docs/PLATFORMS.md](docs/PLATFORMS.md) for native build commands and platform checks.

## Build and contribute

Sidestep uses Rust and native platform backends. With the required build tools installed, run:

```sh
cargo build --locked --release
cargo test --locked --release --lib --bin Sidestep -- --test-threads=1
```

[Report a bug](https://github.com/knife8435/sidestep/issues) · [Build and test](docs/BUILDING.md) · [Release guide](docs/RELEASING.md) · [Changelog](CHANGELOG.md)

## License

The original code and Pip artwork are available under the [MIT License](LICENSE). WebP and Rust dependencies retain their own licenses. Imported pets belong to their respective creators.
