<p align="center">
  <img src="assets/branding/logo.png" width="104" height="104" alt="Pip, a red panda wearing a mint scarf">
</p>

<h1 align="center">Sidestep</h1>

<p align="center">A desktop pet that gives your cursor some room.</p>

<p align="center">
  <strong><a href="https://github.com/knife8435/sidestep/releases/tag/v1.1.0.1">v1.1.0.1</a></strong> · Windows x64
</p>

<p align="center">
  <a href="https://github.com/knife8435/sidestep/releases/download/v1.1.0.1/Sidestep-Setup-win-x64.exe">Online Setup</a> ·
  <a href="https://github.com/knife8435/sidestep/releases/download/v1.1.0.1/Sidestep-Portable-win-x64.exe">Portable EXE</a> ·
  <a href="docs/USAGE.md">User guide</a> ·
  <a href="docs/PETS.md">Make a pet</a>
</p>

Meet Pip. Move your pointer close and Pip scoots aside. Once the pointer moves away, Pip returns home. The overlay lets clicks pass through to the windows underneath. Pip runs offline with no account, API key, or coding tool required. You can also connect an agent to see its activity on your desktop.

## What's new in v1.1.0.1

This hotfix improves recovery from damaged preferences, keeps expired captions out of Settings and tray tips, and adds three controls.

- **Rules → Use app rules** pauses automatic hiding for specific apps without deleting your list.
- **Harnesses → Work timeout** clears work status after 5, 15, or 30 minutes without a progress event. Choose a longer timeout for quiet tasks.
- **Accessibility → Dodge pause** keeps Pip still for 700 ms, 2 seconds, or 5 seconds after you bring Pip home or finish dragging.

## Windows Settings

<table>
  <tr>
    <th scope="col" width="50%">Pet and live preview</th>
    <th scope="col" width="50%">Harnesses and activity</th>
  </tr>
  <tr>
    <td align="center"><a href="docs/images/pet.png"><img src="docs/images/pet.png" width="450" alt="Pet settings with Pip in the light System palette"></a></td>
    <td align="center"><a href="docs/images/agents.png"><img src="docs/images/agents.png" width="450" alt="Harnesses and activity in the light System palette with an approval bubble preview"></a></td>
  </tr>
  <tr>
    <td align="center">Pick a pet, import a pack, or set Pip's home.</td>
    <td align="center">Connect a tool or try a reaction with every connection off.</td>
  </tr>
  <tr>
    <th scope="col">Behavior and shortcuts</th>
    <th scope="col">Codex activity</th>
  </tr>
  <tr>
    <td align="center"><a href="docs/images/desktop.png"><img src="docs/images/desktop.png" width="450" alt="Behavior page with cursor dodge, fullscreen and screenshot controls, and global shortcuts"></a></td>
    <td align="center"><a href="docs/images/codex.png"><img src="docs/images/codex.png" width="450" alt="Harnesses page with a simulated Codex command bubble, While Active selected, and the Local API off"></a></td>
  </tr>
  <tr>
    <td align="center">Tune dodge speed and return delay, hide during fullscreen or screenshots, and assign global shortcuts.</td>
    <td align="center">Preview a command bubble and choose how long activity stays visible.</td>
  </tr>
</table>

**System** follows Windows light or dark mode using Sidestep's ivory, plum, and orange palette. You can also choose **Light**, **Dark**, **Custom**, or **Follow Sprite**. Windows contrast themes take precedence.

## Get started on Windows

| Download | What to expect |
| --- | --- |
| **Online Setup** | Downloads and verifies the matching Portable EXE, then installs Sidestep for your Windows account. Internet is required for installation. |
| **Portable EXE** | Runs from a writable folder. Settings and imported pets stay in the adjacent `data\` folder. |

Left-click Sidestep's tray icon to open Settings. Hold **Shift** or **Alt** and drag Pip to save a new home. Use **Rules** to hide Pip when specific apps are in front, or **Accessibility** to adjust opacity and motion. Import a GIF, WebP, PNG frame sequence, or [Petdex link](docs/PETS.md#import-from-petdex) from the **Pet** page.

**Upgrading?** From v1.1.0, choose **System → Check for updates**. From v1.0.2–v1.0.4, use **Tray → Updates → Check for updates**. If you're running v1.0.0 or v1.0.1, [upgrade manually](docs/USAGE.md#settings-and-updates) because those versions predate four-part release tags.

## Optional agent activity

Open **Harnesses** to connect **Codex**, **Claude Code**, or **Antigravity**. Choose **Off**, **Labels**, or **Bubbles**. **Temporary** fades after a short time, **While Active** lasts until work ends or times out, and **Always Visible** shows a quiet Idle bubble between events.

Codex can show fixed labels for thinking, commands, reads, edits, searches, and results. Already connected? Choose **Add more activity labels** and review the new hooks in Codex. Native Codex labels do not display or log prompts, command contents, file paths, tool output, or reasoning. **Checking permissions…** means a check is underway. Look in Codex to see whether it needs your input.

Built-in connections work without Node.js or the HTTP API. Other tools can use the [opt-in adapters](adapters/README.md) or [send a local event](docs/USAGE.md#send-a-local-event). The local API is off by default. When enabled, it limits Codex and Claude Code captions to preset messages. Other sources can display custom text, so only send details you're comfortable showing on screen.

## Source and platform previews

Windows x64 is the supported desktop release. To build it, extract the [v1.1.0.1 source ZIP](https://github.com/knife8435/sidestep/archive/refs/tags/v1.1.0.1.zip), follow the [Windows build guide](docs/BUILDING.md), and run `cargo build --locked --release` from the directory containing `Cargo.toml`.

The same source includes time-limited **macOS** and **Linux X11** overlay previews. Follow the [platform guide](docs/PLATFORMS.md#build-and-run-the-preview) to build on the target machine. The previews show Pip without the Windows Settings UI, desktop bubbles, native hook installation, or updater. Linux needs composited X11. The older v1.1.0 Linux tarball contains only a simulation script.

[Report a bug](https://github.com/knife8435/sidestep/issues) · [v1.1.0.1 release notes](https://github.com/knife8435/sidestep/releases/tag/v1.1.0.1)

## License

The original code and Pip artwork are available under the [MIT License](LICENSE). Bundled dependencies retain their own licenses. Imported pets belong to their respective creators.
