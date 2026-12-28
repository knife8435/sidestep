# Sidestep v1.1.1 · Windows x64

[Release notes](docs/RELEASE-NOTES-1.1.1.md) · [Publishing checklist](docs/RELEASING.md). Cargo, MCP and Windows product version 1.1.1. Windows file version 1.1.1.0. Package verification passed for the matched unsigned EXEs and MSI rules. Check real upgrades from both v1.1.0 and v1.1.0.1 in a VM. macOS and Linux X11 remain timed source previews.

## New in v1.1.1

- The [six features](FEATURES.md) keep the existing six Settings pages. Windows adds temporary tray hide reasons, per-client native signal receipts for the current run, state-only captions, keyboard placement, stationary hover clearing and steady bubble colors. See [usage](docs/USAGE.md).
- `StateOnlyCaptions`, `ClearOnHover` and `SteadyBubbleColors` default to false and recover independently. Both previews load them. AppKit adds a status row and state-only tip. Both previews support hover clearing and custom placement. X11 has no tray.
- Reviewed 100% and 200% Settings renders with reduced motion, High Contrast, Custom, Follow Sprite and longer test translations. Adjusted focus spacing and checked the swatch against actual bubble pixels for transparent idle frames.

### Update review

- **High · privacy** — Compact or unevenly spaced Codex and Claude Code names missed the HTTP filter. Normalize them before dispatch. Strip session IDs and state-only detail from Settings, show only rule filenames and omit directories from hook errors. Covered by sentinel, path and rule-removal tests in `core/feed.rs`, `app/tests.rs` and `hooks/tests.rs`. Fixes in `core/activity.rs`, `core/app_rules.rs`, `app.rs` and `hooks.rs`.
- **Medium · activity and visibility** — Old events could replace renewed work after 96 other receipts. Expired requests could evict live work on a full board. Track live receipt times and advance the clock before delivery in `core/activity.rs`, `app.rs` and `platform/portable.rs`. Windows now clears tray text immediately on mute or Hide and checks visibility before restoring captions. Tests cover queue pressure, actual loopback delay, screenshot grace and 64 Hide/Show cycles.
- **Low · appearance** — Transparent frames used different desktop and preview fallbacks. Both now try idle before the theme. Follow Sprite keeps readable control outlines when idle has no color. See `core/sprite_color.rs` and `dashboard/{controls,theme,tests}.rs`. Added legacy profile and malformed hex cases in `core/config.rs`.

## Previous hotfix (v1.1.0.1)

- Phase 1 fixed malformed profile recovery, wildcard matching, screenshot grace after Hide/Show, cancelled-drag placement and caching of temporary update URLs. See `core/config.rs`, `core/app_rules.rs`, `capture.rs`, `app.rs` and `update.rs` in `src/`.
- Queued captions retain their original deadlines. Codex handles escaped model status. Codex and Claude HTTP events accept only known messages for each state. Other local sources retain explicit public captions. See `core/activity.rs`, `core/codex.rs`, `core/feed.rs` and [adapter guidance](adapters/README.md).
- [Three settings](docs/PLATFORMS.md#three-settings-to-vary) let you pause rules without deleting them, extend quiet work reactions and adjust the pause after summoning or dropping the pet. Defaults remain on, five minutes and 700 ms. Windows has localized Settings controls. Both previews read these preferences at launch.
- `core/placement.rs` unifies dock and custom positioning. The native bridges preserve a Hide after Summon, match macOS bundle names and IDs, and ignore minimized X11 windows. The preview workflow checks binary format and bundled bytes.
- Phase 3 fixed a hidden timer overflow, Codex Desktop aliases and expired or muted captions in Settings and tray tips. Keyboard labels and contrast icons were improved in `dashboard/`. No screen capture exclusion flags were found.

## Verification and next checks

- The v1.1.1 source passed `cargo build --locked --release` and `scripts/verify.ps1` with isolated profiles and localhost access. Passed 102 core, 166 Windows, 11 Setup, 20 standalone and 14 adapter tests. Formatting, both Clippy modes, mock signing and local update checks passed. Keep Windows UI tests serial while the historical parallel crash remains unresolved.
- Seeded tests exercise 60,000+ event submissions near clock boundaries, damaged preferences, 512 sprite cases, 20,000 visibility transitions and 20,000 mixed-DPI placements. Reviewed representative native Settings renders.
- Windows-host Rust metadata, Clippy and mock replays passed for both preview branches, plus 6 scheduling and 10 portable transport tests. Native target checks for Linux x64 and macOS ARM64 stopped at E0463 because the standard libraries are missing. Run the [native workflow](.github/workflows/native-previews.yml) and test on real desktops.
- [Test macOS and Linux](docs/PLATFORMS.md#live-test-checklist) for permissions, monitors, sharing, shortcuts, status, X11 and Wayland limits and synthetic events. Both previews lack Settings, speech bubbles, hook installation and updates. [Windows checks](docs/PLATFORMS.md#windows-only-follow-up) include live clients, capture tools, accessibility, power and upgrades. Native hooks have no turn ID. Full per-control UI Automation remains open.

## Proposed next (deferred)

Revisit start-hidden after adding a recovery path to X11. Revisit Current Pet navigation when the other hosts have Settings.
