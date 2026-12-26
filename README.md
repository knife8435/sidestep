<p align="center">
  <img src="assets/branding/logo.png" width="104" height="104" alt="Pip, a red panda in a mint scarf">
</p>

<h1 align="center">Sidestep</h1>

<p align="center">
  A Windows desktop pet with a sense of personal space.
</p>

<p align="center">
  <a href="https://github.com/knife8435/sidestep/releases"><strong>Download for Windows x64</strong></a> ·
  <a href="docs/USAGE.md">User guide</a> ·
  <a href="docs/PETS.md">Make a pet</a> ·
  <a href="docs/BUILDING.md">Build from source</a>
</p>

Meet Pip. Move your pointer near this little red panda and Pip scoots aside. Once the coast is clear, Pip heads home. Clicks pass through to your desktop, even when the pet is sitting on a button.

Sidestep runs on its own, offline, without an AI account or API key. Connect a coding tool if you'd like your pet to react when work starts, an approval is waiting or a task finishes.

<p align="center">
  <img src="docs/images/pet.png" width="49%" alt="Pet settings in the light theme with Pip and four movement and size sliders">
  <img src="docs/images/agents.png" width="49%" alt="Agents settings in the dark theme with optional connections and reaction previews">
</p>

## Get started

1. Download **`Sidestep-Portable-win-x64.zip`** from [Releases](https://github.com/knife8435/sidestep/releases).
2. Extract the whole ZIP to a writable folder and run **`Sidestep.exe`**.
3. Hold **Shift** or **Alt** and drag Pip to set a new home. Click the tray icon to open settings.

Keep `Sidestep.portable` beside the executable. Your settings and imported pets live in the adjacent `data` folder. The portable build is unsigned. You can compare its SHA-256 with the release checksum using the [user guide](docs/USAGE.md).

## Make it yours

- **Movement** · Tune trigger distance, dodge speed, return delay and size. Click any value to type it.
- **Pets** · Drop in an animated GIF, WebP, PNG sequence or [custom sprite pack](docs/PETS.md).
- **Appearance** · Follow Windows or choose a light or dark theme. Buttons use your Windows Link Select pointer.
- **Reactions** · Try a preview in **Agents**, connect Codex, Claude Code or Antigravity, or send your own [local events](adapters/README.md).

The local API starts off. Sidestep checks GitHub for updates at startup at most once a day. Turn off **Check on startup** in the tray’s **Updates** menu to skip these requests. Downloads and installation are manual.

## Build and contribute

Sidestep uses Rust and native Win32. With the [Windows build tools](docs/BUILDING.md) installed, run this in the source folder.

```powershell
cargo run --locked --release -- --settings
```

[Report a bug](https://github.com/knife8435/sidestep/issues) · [Build and test](docs/BUILDING.md) · [Release guide](docs/RELEASING.md) · [Changelog](CHANGELOG.md)

## License

The original code and Pip artwork are available under the [MIT License](LICENSE). [WebP](https://github.com/knife8435/sidestep/tree/main/third_party/libwebp) and Rust dependencies retain their own licenses. The download includes third-party notices. Imported pets belong to their respective creators.
