# Build Sidestep

Use Windows x64 for the desktop app and release packages. The executable includes Pip, the tray icon, the settings artwork and the WebP decoder. You can compile the checked-in assets without Node.js. See [Desktop platforms](PLATFORMS.md) for the macOS and Linux X11 preview builds.

## Prerequisites

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with **Desktop development with C++**, the MSVC x64 tools and a Windows SDK. The SDK provides `rc.exe` for the icon, DPI manifest and version information.
- [Rust via rustup](https://rustup.rs/) with the stable `x86_64-pc-windows-msvc` toolchain. Check the `host` line of `rustc -vV`.
- [PowerShell 7](https://github.com/PowerShell/PowerShell/releases) for the scripts. For all checks, also install [Node.js](https://nodejs.org/) 18 or newer, Git for Windows or a POSIX `sh`, and curl.
- Packaging uses the Windows Installer service and its built-in COM interface. No separate installer authoring tools are required.

## Compile and run

Use a source checkout or extract GitHub’s **Source code** ZIP. If you already have the source, start in the folder containing `Cargo.toml` and skip the first two commands.

```powershell
git clone https://github.com/knife8435/sidestep.git
Set-Location sidestep
cargo build --locked --release
```

The first build downloads the crates pinned in `Cargo.lock`. Subsequent builds can use `cargo build --locked --release --offline` with those crates cached. If `rc.exe` cannot be found, set `$env:RC` to its full path or use a Visual Studio developer shell.

Running `.\target\release\Sidestep.exe --settings` uses `%LOCALAPPDATA%\Sidestep-Rust` by default. An unmarked development build offers downloads only. Setup upgrades require the installed copy in its MSI directory. To try an isolated copy, first quit any running Sidestep from the tray. Run these commands in the source root to start with an empty portable profile and update checks disabled.

```powershell
$trial = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("Sidestep-" + [guid]::NewGuid()))
Copy-Item .\target\release\Sidestep.exe $trial.FullName
New-Item -ItemType File -Path (Join-Path $trial.FullName 'Sidestep.portable')
New-Item -ItemType Directory -Path (Join-Path $trial.FullName 'data')
Set-Content (Join-Path $trial.FullName 'data\preferences.json') '{"AutoUpdate":false,"UpdateUrl":""}' -Encoding utf8
& (Join-Path $trial.FullName 'Sidestep.exe') --settings
```

## Run the checks

Use a disposable Windows desktop for native window tests. Quit the app first. The tests use temporary profiles, synthetic client files and loopback ports. Leave **Run at startup** and agent connections off when trying the app manually.

```powershell
rustup component add rustfmt clippy
.\scripts\verify.ps1
```

This checks formatting and Clippy, runs adapter tests, then runs the optimized Rust suite against a temporary update server. For a quick pass without the mock update server, use `cargo test --locked --release -- --test-threads=1`. Tests that require the update server skip their network steps in that mode. Listener tests still need access to loopback.

For focused checks, run these commands. They simulate foreground coverage, hotkey conflicts and GitHub responses. The portable restart test replaces a running copy of the test binary in a temporary folder. Setup tests check downloads and restart decisions without installing anything.

```powershell
cargo test --locked --release --lib -- --test-threads=1
cargo test --locked --release --bin Sidestep -- fullscreen hotkey shortcut --test-threads=1
cargo test --locked --release --features standalone --bin Sidestep -- capture battery bubble petdex --test-threads=1
cargo test --locked --release --bin Sidestep -- update:: apply:: restart:: --test-threads=1
cargo test --locked --release --features web-setup --bin SidestepSetup -- --test-threads=1
```

## Build the Windows downloads

```powershell
.\scripts\package.ps1 -Verify
.\scripts\verify.ps1 -Artifacts .\dist
```

Use the files in `dist\` for distribution. Pass `-OutputDirectory` to the package script to choose a different destination.

| File | Purpose |
| --- | --- |
| `Sidestep-Portable-win-x64.exe` | Single-file build with the `standalone` feature and embedded notices. Runs directly and supplies the app for Setup and updates. |
| `Sidestep-Setup-win-x64.exe` | Online installer built with `web-setup`. Embeds the Windows Installer database and the portable EXE’s exact size and SHA-256. |

Packaging links the VC runtime statically, checks the Windows version resources and architecture, and collects notices. A bare Cargo build of `SidestepSetup` lacks the release data required to install. Publish both EXEs unchanged from the same packaging run.

The portable EXE stores settings in `data\` beside it. Setup downloads that EXE from its own release, verifies it and installs it as `Sidestep.exe` with a `Sidestep.installed` marker for AppData storage. The guides and [optional adapters](../adapters/README.md) stay in the source repository.

The verification commands serve the portable EXE from a local update server and check the installer package without installing Sidestep. See the [release guide](RELEASING.md) for the GitHub download check.

## Source map

| Path | What lives there |
| --- | --- |
| `src/core/` | Shared preferences, localization, visibility, motion, cadence, events, manifests and colors |
| `locales/` | Embedded English catalog and optional translation catalogs |
| `src/platform/`, `src/platform.rs` | Win32 backend and native AppKit and X11 preview adapters |
| `src/main.rs`, `src/app.rs` | Startup, Windows event loop, signals and commands |
| `src/startup.rs` | Optional per-user Windows Startup shortcut, target checks and removal |
| `src/layer.rs`, `src/motion.rs`, `src/position.rs` | Win32 overlay, cursor and monitor positions, and desktop motion integration |
| `src/fullscreen.rs`, `src/hotkeys.rs`, `src/native.rs` | Foreground monitor checks, global shortcuts and Win32 messages |
| `src/capture.rs`, `src/battery.rs` | Screenshot suppression, power status and animation timing |
| `src/dashboard/`, `src/menu.rs`, `src/config.rs` | Settings, native menus and saved preferences |
| `src/sprites/`, `assets/pip/` | Image decoding, sprite packs, animation and original artwork |
| `src/petdex.rs`, `src/dialogs.rs` | Petdex link validation, clipboard import and temporary ZIP downloads |
| `src/activity.rs`, `src/feed.rs`, `src/hooks.rs` | Windows activity rendering, local HTTP integration and agent connections |
| `src/update.rs`, `src/download.rs`, `updates/` | Update checks, shared WinHTTP downloads and the local test server |
| `src/apply.rs`, `src/restart.rs`, `src/setup/upgrade.rs` | Portable replacement and rollback, process handoff and installed upgrades |
| `src/setup/`, `scripts/setup-msi.ps1`, `scripts/test-msi.ps1` | Web installer, per-user Windows Installer database and package checks |
| `scripts/test-downloads.ps1` | Local Setup and EXE verification and corruption tests |
| `build.rs`, `sidestep.rc`, `resources/` | Generate Windows resources from Cargo, including the optional [hotfix revision](RELEASING.md#build-and-check-the-downloads) |
| `third_party/libwebp/` | Embedded decoder DLLs, hashes and license |

## Add a Settings language

Add a UTF-8 JSON file in `locales/` named with the language tag, such as `fr.json` or `pt-BR.json`. Use the same structure as [`en.json`](../locales/en.json). Set `name` to the language's display name and translate the values in `strings`. Keep the keys and named placeholders such as `{agent}` unchanged.

The next build embeds the file and adds it to **System → Language** without Rust changes. With **System** selected, Sidestep tries the system language tag and then shorter tags such as `pt` for `pt-BR`. Missing or blank translations use English. Text sent by an external harness stays as supplied.

## Regenerate the artwork

Run these commands from the source root. They overwrite the generated art and produce optional preview sheets ignored by Git. The generators use only Node’s standard library.

```powershell
node .\assets\pip\generate.cjs
node .\assets\pip\meadow.cjs
node .\assets\branding\generate.cjs
```

The [logo](../assets/branding/logo.png) and [GitHub social preview](../assets/branding/social-preview.png) come from the same pixel art as the app.

For Settings and bubble images, set `$env:SIDESTEP_RENDER_DIR` to a scratch folder and run `cargo test --locked --release --bin Sidestep -- dashboard::tests:: --test-threads=1`. Review the exports before copying them to `docs/images/`. Remove the environment variable when finished.

| Render | Documentation image |
| --- | --- |
| `Logo-Light-125.png` | `pet.png` |
| `Logo-Light-reaction-125.png` | `agents.png` |
| `Codex-running-125.png` | `codex.png` |
| `Logo-Light-behavior-125.png` | `desktop.png` |
| `Sprite-bubble.png` | `bubble-sprite.png` |
| `Contrast-bubble.png` | `bubble-contrast.png` |
