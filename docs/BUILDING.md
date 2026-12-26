# Build Sidestep

Use Windows x64. The executable includes Pip, the tray icon, the settings artwork and the WebP decoder. You can compile the checked-in assets without Node.js.

## Prerequisites

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with **Desktop development with C++**, the MSVC x64 tools and a Windows SDK. The SDK provides `rc.exe` for the icon, DPI manifest and version information.
- [Rust via rustup](https://rustup.rs/) with the stable `x86_64-pc-windows-msvc` toolchain. Check the `host` line of `rustc -vV`.
- [PowerShell 7](https://github.com/PowerShell/PowerShell/releases) for the scripts. For all checks, also install [Node.js](https://nodejs.org/) 18 or newer, Git for Windows or a POSIX `sh`, and curl.

## Compile and run

Use a source checkout or extract GitHub’s **Source code** ZIP. If you already have the source, start in the folder containing `Cargo.toml` and skip the first two commands.

```powershell
git clone https://github.com/knife8435/sidestep.git
Set-Location sidestep
cargo build --release --locked
.\target\release\Sidestep.exe --settings
```

The first build downloads the crates pinned in `Cargo.lock`. Subsequent builds can use `cargo build --locked --release --offline` with those crates cached. If `rc.exe` cannot be found, set `$env:RC` to its full path or use a Visual Studio developer shell.

A normal build uses `%LOCALAPPDATA%\Sidestep-Rust`. To try an isolated copy, first quit any running Sidestep from the tray. Run these commands in the source root to start with an empty portable profile and startup update checks disabled.

```powershell
$trial = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("Sidestep-" + [guid]::NewGuid()))
Copy-Item .\target\release\Sidestep.exe $trial.FullName
New-Item -ItemType File -Path (Join-Path $trial.FullName 'Sidestep.portable')
New-Item -ItemType Directory -Path (Join-Path $trial.FullName 'data')
Set-Content (Join-Path $trial.FullName 'data\preferences.json') '{"AutoUpdate":false}' -Encoding utf8
& (Join-Path $trial.FullName 'Sidestep.exe') --settings
```

## Run the checks

Use an interactive Windows desktop for native window tests. Quit the app first. The tests use temporary profiles and loopback ports. Client connection tests edit synthetic files.

```powershell
rustup component add rustfmt clippy
.\scripts\verify.ps1
```

This checks formatting and Clippy, runs adapter tests, then runs the optimized Rust suite against a temporary update server. For one quick pass without the mock server, use `cargo test --locked --release`. Tests that require the server skip their network steps in that mode.

## Make a portable release

```powershell
.\scripts\package.ps1 -Verify
.\scripts\verify.ps1 -Artifacts .\dist
```

Packaging runs the Rust tests, links the VC runtime statically, checks the executable version and architecture, collects license notices and checks every ZIP entry. The second command exercises the actual ZIP with a local mock update. Find `Sidestep-Portable-win-x64.zip` and `SHA256SUMS.txt` in `dist\`. Pass `-OutputDirectory` to the package script to choose a different destination. See [Releasing](RELEASING.md) for GitHub setup.

## Source map

| Path | What lives there |
| --- | --- |
| `src/main.rs`, `src/app.rs` | Startup, event loop, signals and commands |
| `src/layer.rs`, `src/motion.rs`, `src/position.rs` | Transparent overlay, cursor avoidance and monitor placement |
| `src/dashboard/`, `src/menu.rs`, `src/config.rs` | Settings, native menus and saved preferences |
| `src/sprites/`, `assets/pip/` | Image decoding, sprite packs, animation and original artwork |
| `src/activity.rs`, `src/feed.rs`, `src/hooks.rs` | Event priority, local HTTP and agent connections |
| `src/update.rs`, `updates/` | GitHub Releases, ZIP verification and the local test server |
| `build.rs`, `sidestep.rc`, `resources/` | Windows resources generated using the Cargo version |
| `third_party/libwebp/` | Embedded decoder DLLs, hashes and license |

## Regenerate the artwork

Run these commands from the source root. They overwrite the generated art and produce optional preview sheets ignored by Git. The generators use only Node’s standard library.

```powershell
node .\assets\pip\generate.cjs
node .\assets\pip\meadow.cjs
node .\assets\branding\generate.cjs
```

The [logo](../assets/branding/logo.png) and [GitHub social preview](../assets/branding/social-preview.png) come from the same pixel art as the app. For settings images, set `$env:SIDESTEP_RENDER_DIR` to a scratch folder and run `cargo test --release --locked render_both_tabs`. Review `Light-125.png` and `Dark-agents.png` before copying them to `docs/images/pet.png` and `docs/images/agents.png`. Remove the environment variable when finished.
