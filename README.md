<p align="center">
  <img src="assets/branding/logo.png" width="104" height="104" alt="Pip, a red panda in a mint scarf">
</p>

<h1 align="center">Sidestep</h1>

<p align="center">
  A calm desktop companion with a sense of personal space.
</p>

<p align="center">
  <a href="https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Setup-win-x64.exe"><strong>Online Setup</strong></a> ·
  <a href="https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Portable-win-x64.exe"><strong>Portable EXE</strong></a> ·
  <a href="docs/USAGE.md">User guide</a> ·
  <a href="docs/PETS.md">Make a pet</a> ·
  <a href="docs/BUILDING.md">Build from source</a> ·
  <a href="docs/RELEASE-NOTES-1.1.0.md">Release notes</a>
</p>

Meet Pip. Move your pointer near this little red panda and Pip scoots aside. Once the coast is clear, Pip heads home. Clicks pass through to your desktop, even when the pet is sitting on a button.

Sidestep runs offline without an AI account or API key. Connect a coding tool if you'd like your pet to react when work starts, permissions are checked or a task finishes.

> **[New in v1.1.0](CHANGELOG.md#110)** · Settings has six sections and a live pet preview. Customize the colors or let them follow your pet. Choose how long speech bubbles stay visible and see more stages of [Codex activity](docs/USAGE.md#codex-connections).

<p align="center">
  <img src="docs/images/pet.png" width="49%" alt="Pet settings with the live Pip preview">
  <img src="docs/images/agents.png" width="49%" alt="Harness settings and the activity preview">
</p>

## The v1.1.0 workspace

Sidestep 1.1.0 uses a compact six section Settings window built around a live pet preview. **Pet**, **Behavior**, **Rules**, **Harnesses**, **Accessibility** and **System** keep related controls together with short helper text. The **System** theme follows the Sidestep logo by default. **Custom** and **Follow Sprite** palettes include contrast protection, and **Harnesses** exposes Temporary, While Active and Always Visible bubble durations.

The Windows release includes the full Settings experience, native Codex and Claude Code connections, optional local events, pet importing, updates and the tray controls. Native macOS and Linux X11 builds are preview overlays that exercise the shared core and local event contract. They are unsigned development artifacts and do not include the Windows Settings window, native hook installer or updater.

## Get started on Windows x64

Choose **one** download. Both include Pip, the image decoder and built-in agent connections.

| Download | How to use it |
| --- | --- |
| [Online Setup](https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Setup-win-x64.exe) | **Recommended.** Setup downloads and verifies the app directly from the matching GitHub release. Open **Sidestep** from Start or the optional desktop shortcut. Pets and settings live in your Windows profile. |
| [Portable EXE](https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Portable-win-x64.exe) | Put the single file in a writable folder and run it, even offline. Pets and settings stay in `data\` beside it. |

You can [verify the size and SHA-256 of either EXE](docs/USAGE.md#first-launch) against GitHub’s release information before opening it. Signing is optional for release builds.

Hold **Shift** or **Alt** and drag Pip to set a new home. Click the tray icon to open settings.

Want Pip to greet you when you sign in? Turn on **Run at startup** in **System**. It starts off and applies only to your Windows account.

## Make it yours

- In **Pet**, adjust size, set a home, or drop in an animated GIF, WebP, PNG sequence or [custom sprite pack](docs/PETS.md).
- In **Behavior**, tune cursor dodge, [choose when to hide Pip](docs/USAGE.md#fullscreen-and-shortcuts), adjust battery saver or set shortcuts to show, hide or bring Pip home.
- In **Rules**, pick the apps that should hide Pip while they are in front.
- In **Accessibility**, adjust opacity, reduce motion and set high contrast. Preview those choices alongside your pet.
- In **System**, follow Windows, pick a light or dark theme, enter [six-digit hex colors](docs/USAGE.md#appearance-and-language) or choose **Follow Sprite**.
- In **Harnesses**, choose **Activity → Bubbles**, then try **Waiting**. Connect Codex, Claude Code or Antigravity directly. Other tools can send events through [command hooks, MCP or the local API](adapters/README.md).

New Codex connections include model and tool activity. If you already connected Codex, use **Harnesses → Add more activity labels** to keep your original four hooks and add the extra events. **Checking permissions…** can appear during automatic review even when Codex needs no input from you.

The local API starts off. You can also use an [optional Windows preset](adapters/README.md) for Codex, Claude Code, Antigravity, Gemini CLI, Copilot CLI or Aider. Choose one connection method per client.

## Updates

Sidestep checks GitHub for updates at launch at most once a day. To skip these requests, turn off **Check on startup** in **System**.

When a new version is available, choose **Update and restart** in **System** and confirm the version. Sidestep checks the download against GitHub’s SHA-256 digest, then replaces the portable EXE or opens Setup for installed copies. Custom feeds only offer downloads. See [how to update and keep your settings](docs/USAGE.md#settings-and-updates).

## Build and contribute

Sidestep uses Rust and native Win32. With the [Windows build tools](docs/BUILDING.md) installed, run this in the source folder.

```powershell
cargo run --locked --release -- --settings
```

[Report a bug](https://github.com/knife8435/sidestep/issues) · [Build and test](docs/BUILDING.md) · [Release guide](docs/RELEASING.md) · [Changelog](CHANGELOG.md)

The shared core also powers the [macOS and Linux X11 overlay previews](docs/PLATFORMS.md). Windows x64 is the supported desktop and release platform for v1.1.0.

## License

The original code and Pip artwork are available under the [MIT License](LICENSE). [WebP](third_party/libwebp/) and Rust dependencies retain their own licenses. Both EXEs include third-party notices. Imported pets belong to their respective creators.
