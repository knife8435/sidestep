<p align="center">
  <img src="assets/branding/logo.png" width="104" height="104" alt="Pip, a red panda in a mint scarf">
</p>

<h1 align="center">Sidestep</h1>

<p align="center">
  A Windows desktop pet with a sense of personal space.
</p>

<p align="center">
  <a href="https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Setup-win-x64.exe"><strong>Online Setup</strong></a> ·
  <a href="https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Portable-win-x64.exe"><strong>Portable EXE</strong></a> ·
  <a href="docs/USAGE.md">User guide</a> ·
  <a href="docs/PETS.md">Make a pet</a> ·
  <a href="docs/BUILDING.md">Build from source</a>
</p>

Meet Pip. Move your pointer near this little red panda and Pip scoots aside. Once the coast is clear, Pip heads home. Clicks pass through to your desktop, even when the pet is sitting on a button.

Sidestep runs offline without an AI account or API key. Connect a coding tool if you'd like your pet to react when work starts, an approval is waiting or a task finishes.

> **[New in v1.0.4](CHANGELOG.md#104)** · Hide the pet in selected apps, adjust motion and opacity, and use Windows high contrast. Speech bubbles match the current sprite, and Windows Codex hooks launch reliably from PowerShell.

<p align="center">
  <img src="docs/images/pet.png" width="49%" alt="Pet settings in the light theme with Pip and four movement and size sliders">
  <img src="docs/images/agents.png" width="49%" alt="Agents settings in the dark theme with a speech bubble preview">
</p>

## Get started on Windows x64

Choose **one** download. Both include Pip, the image decoder and built-in agent connections.

| Download | How to use it |
| --- | --- |
| [Online Setup](https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Setup-win-x64.exe) | **Recommended.** Setup downloads and verifies the app directly from the matching GitHub release. Open **Sidestep** from Start or the optional desktop shortcut. Pets and settings live in your Windows profile. |
| [Portable EXE](https://github.com/knife8435/sidestep/releases/latest/download/Sidestep-Portable-win-x64.exe) | Put the single file in a writable folder and run it, even offline. Pets and settings stay in `data\` beside it. |

The downloads are unsigned. You can [verify the size and SHA-256 of either EXE](docs/USAGE.md#first-launch) against GitHub’s release information before opening it.

Hold **Shift** or **Alt** and drag Pip to set a new home. Click the tray icon to open settings.

Want Pip to greet you when you sign in? Turn on **Run at startup** at the bottom left of Settings. It starts off and applies only to your Windows account.

## Make it yours

- **Movement** · Tune trigger distance, dodge speed, return delay and size. Click any value to type it.
- **Desktop** · Pip steps out of fullscreen games and videos by default. [Choose when to hide Pip](docs/USAGE.md#fullscreen-and-shortcuts), adjust battery saver or set shortcuts to show, hide or bring Pip home.
- **Pets** · Drop in an animated GIF, WebP, PNG sequence or [custom sprite pack](docs/PETS.md).
- **Appearance** · Follow Windows or choose a light or dark theme. Buttons use your Windows Link Select pointer.
- **Reactions** · Choose **Agents → Activity → Bubbles**, then try **Waiting**. Connect Codex, Claude Code or Antigravity directly. Other tools can send events through [command hooks, MCP or the local API](adapters/README.md).

The local API starts off. For more detailed events, preview an [optional Windows preset](adapters/README.md) for Codex, Claude Code, Antigravity, Gemini CLI, Copilot CLI or Aider. The presets live in this repository. Choose one connection method per client.

## Updates

Sidestep checks GitHub for updates at launch at most once a day. To skip these requests, turn off **Check on startup** in the tray’s **Updates** menu.

When a new version is available, choose **Update and restart** from the tray and confirm the version. Sidestep checks the download against GitHub’s SHA-256 digest, then replaces the portable EXE or opens Setup for installed copies. Custom feeds only offer downloads. See [how to update and keep your settings](docs/USAGE.md#settings-and-updates).

## Build and contribute

Sidestep uses Rust and native Win32. With the [Windows build tools](docs/BUILDING.md) installed, run this in the source folder.

```powershell
cargo run --locked --release -- --settings
```

[Report a bug](https://github.com/knife8435/sidestep/issues) · [Build and test](docs/BUILDING.md) · [Release guide](docs/RELEASING.md) · [Changelog](CHANGELOG.md)

## License

The original code and Pip artwork are available under the [MIT License](LICENSE). [WebP](third_party/libwebp/) and Rust dependencies retain their own licenses. Both EXEs include third-party notices. Imported pets belong to their respective creators.
