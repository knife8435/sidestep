# Sidestep v1.1.0.1 · Windows hotfix

Cargo uses `1.1.0+1`. The Windows binaries, GitHub tag and MCP use the dotted revision. See the [release notes](docs/RELEASE-NOTES-1.1.0.1.md) and [publishing checklist](docs/RELEASING.md). Test the installed upgrade from v1.1.0 in a VM because both MSI packages use the same three-field version.

Windows x64 has the full desktop UI. The `sidestep_core` library and `PlatformBackend` support timed macOS and X11 overlay previews. Build this revision for testing. The original Linux download contains a simulation script.

## Changes

- Phase 1 fixed malformed profile recovery, wildcard matching, screenshot grace after Hide/Show, cancelled-drag placement and caching of temporary update URLs. See `core/config.rs`, `core/app_rules.rs`, `capture.rs`, `app.rs` and `update.rs` in `src/`.
- Queued captions retain their original deadlines. Codex handles escaped model status. Codex and Claude HTTP events accept only known messages for each state. Other local sources retain explicit public captions. See `core/activity.rs`, `core/codex.rs`, `core/feed.rs` and [adapter guidance](adapters/README.md).
- [Three settings](docs/PLATFORMS.md#three-settings-to-vary) let you pause rules without deleting them, extend quiet work reactions and adjust the pause after summoning or dropping the pet. Defaults remain on, five minutes and 700 ms. Windows has localized Settings controls. Both previews read these preferences at launch.
- `core/placement.rs` unifies dock and custom positioning. The native bridges preserve a Hide after Summon, match macOS bundle names and IDs, and ignore minimized X11 windows. The preview workflow checks binary format and bundled bytes.
- Phase 3 fixed a hidden timer overflow, Codex Desktop aliases and expired or muted captions in Settings and tray tips. Keyboard labels and contrast icons were improved in `dashboard/`. No screen capture exclusion flags were found.

## Verification and next checks

- Windows passed `cargo build --locked --release` and `scripts/verify.ps1` on an isolated desktop. Results were 91 core, 146 Windows, 11 Setup, 19 standalone and 14 Node tests. Formatting, both Clippy modes, mock signing and local update checks passed. Keep Windows UI tests serial while the historical parallel crash remains unresolved.
- Seeded tests exercise 60,000+ event submissions near clock boundaries, damaged preferences, 512 sprite cases, 20,000 visibility transitions and 20,000 mixed-DPI placements. Reviewed representative native Settings renders.
- Windows-host mocks passed portable Rust checks, 5 scheduling tests and 9 transport tests. Neither native binary was built here. The two target checks stopped at missing Rust targets. The [native workflow](.github/workflows/native-previews.yml) still needs a run on this revision.
- [Test macOS and Linux](docs/PLATFORMS.md#live-test-checklist) for permissions, monitors, sharing, shortcuts, status, X11 and Wayland limits and synthetic events. Both previews lack Settings, speech bubbles, hook installation and updates. [Windows checks](docs/PLATFORMS.md#windows-only-follow-up) include live clients, capture tools, accessibility, power and upgrades. Native hooks have no turn ID. Full per-control UI Automation remains open.

## Proposed next (deferred)

Revisit start-hidden after adding a recovery path to X11. Revisit Current Pet navigation when the other hosts have Settings.
