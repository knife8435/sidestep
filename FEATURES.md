# Sidestep feature brief

The six recommended features are implemented in the v1.1.1 source. This brief records their design and acceptance criteria. Paths below are relative to this repository. Windows x64 has Settings. AppKit and composited Linux X11 run timed overlay previews with a static Pip image, launch-time preferences and optional local events. AppKit has a status menu. X11 tray functions are stubs. Neither preview has a Settings window, speech renderer or hook installer. No proposal requires building those surfaces or assumes native Wayland support.

## Product Principles Snapshot

- Keep ordinary clicks passing through. A pet should yield space without stealing focus, making sound or opening another window.
- Keep decisions in `sidestep_core` under `src/core/`. Let hosts supply desktop facts and draw through `PlatformBackend`. Reuse the existing tick, cached frames and hidden sleep schedule.
- Preserve manual hide → screenshot → fullscreen → app rule → visible precedence. Visible pets remain visible in shares. Never apply capture exclusion.
- Use fixed localized text for new surfaces. Never display or log prompts, commands, paths or private reasoning. Keep HTTP optional and off by default. No history, telemetry or new services.
- Preserve existing profiles and accessibility choices. System High Contrast wins. Reduced Motion gets still frames and no automatic travel. Every action must work from the keyboard.

## Recommended Features

**Shared implementation and acceptance criteria.** Keep the six sidebar pages. Wire Windows controls through `src/dashboard/controls.rs`, `paint.rs`, `window.rs` and the existing View/Action exchange with `src/app.rs`. Include focus order and footer help. Use `src/core/i18n.rs` and `locales/en.json` with English fallback for all copy, including menu text. Check the fixed 916 × 558 layout at 100% and 200% scaling with long translations, contrast on and motion reduced.

For each new preference, update `Preferences`, its default and per-field recovery in `src/core/config.rs`. Use the existing delayed save path. Test missing, wrong-type and round-tripped values alongside an unrelated disabled setting. Use isolated profiles, synthetic events and fake clocks. Run core tests and serial Windows UI tests, then exercise supported preview behavior on native hosts. The checks below are acceptance plans.

### Quick Wins

#### 1. Why is my pet hidden?

Show the current hide reason when someone checks the tray.

- **Codebase seam.** `src/core/platform.rs::resolve_visibility` already provides the answer. Windows passes only the manual visibility flag to `src/menu.rs::tray_items`. A user can see “Hide pet” while the desktop is empty.
- **UX and default.** When temporarily suppressed, replace the disabled Current pet row in the tray with “Hidden during screenshot”, “Hidden in fullscreen” or “Hidden by app rule”. Manual hide keeps Show pet and the normal pet row. Keep all commands in place. No pop-up, preference or change to pet context menus.
- **Blueprint.** Map the resolved enum to an optional translation key in core. Pass the last resolved state from `App::visibility` when constructing the menu, before menu focus can change the foreground. Keep the manual flag separate for the toggle. Refresh on next open. Never replace a muted activity tooltip with activity text.
- **Platforms.** Windows uses the existing menu. On macOS update a disabled status-menu row on reason changes through `portable.rs`, `bridge.h` and `macos.m` under `src/platform/`. Linux X11 computes the same reason for tests only until it has a menu. No terminal output.
- **Privacy and footprint.** One enum, no app identity, extra process lookup, polling or logging.
- **Verify.** Automate all 16 input combinations and assert menu labels, command order and unchanged toggle semantics. Manually overlap a rule and fullscreen, exit fullscreen, then switch apps. Check manual Hide survives both transitions.
- **Effort / risk.** Small / Low.

#### 2. Native signal receipt

Let someone checking a connection distinguish installed hooks from a signal actually reaching Sidestep.

- **Codebase seam.** `src/hooks.rs::connected` inspects client configuration. “Hooks added” in `agent_controls` cannot show delivery. The preview bypasses the Reactions switch, so it cannot validate the connection either.
- **UX and default.** Keep each Harnesses connection row unchanged. When Connect or Disconnect has focus or hover, append “No native signal this run” or “Native signal received this run” to its footer help. Reset on restart and successful connection changes for that client. Receipt establishes delivery only, never client authenticity or ongoing health.
- **Blueprint.** Keep three in-memory flags for Codex, Claude Code and Antigravity. Mark only validated external `Notice::Signal` dispatches from `src/native.rs` before the Reactions gate. Do not mark in `App::signal` or `receive`, which also serve internal events. Refresh the open View on the first change. Preserve connection inspection, event handling and all hook files. No preference.
- **Platforms.** Windows supplies the native notices. Keep the receipt state independent of Win32 handles. macOS and Linux omit the indicator until equivalent native receivers exist. HTTP traffic never counts.
- **Privacy and footprint.** Three bits of information, no event contents, timestamps, identifiers from arbitrary clients or disk writes.
- **Verify.** Inject notices with Reactions off and on. Assert only the matching flag changes, including after disconnect’s synthetic idle, and that preview and HTTP cannot set it. Manually inspect keyboard help before and after an isolated test signal, then restart.
- **Effort / risk.** Small / Low.

### Core Polish

#### 3. State-only captions

Keep useful text such as “Working…” while removing tool names and custom messages from every display surface.

- **Codebase seam.** `src/core/activity.rs` builds labels with the agent name and can accept public detail from generic adapters. `src/dashboard/ink.rs::render_bubble` independently selects a heading and body. Muting all text currently loses the status too.
- **UX and default.** Add **State only** below Harnesses → Activity in place of the static style hint, moving that hint to focus help. Default `StateOnlyCaptions = false`. Disable when Off and retain its value. When enabled, labels and tray tips show only the localized action. Bubbles show only the localized default body with no heading or empty title gap. Apply immediately to the live preview and current event. Keep “Checking permissions” for native Codex.
- **Blueprint.** Extract fixed action and default body selection from `Event::label` and `Activity::bubble_message`. Project the selected activity into display strings after `caption_at` checks visibility and lifetime. Use that projection for Windows ink, Settings, and both hosts’ tips. Never derive state-only text from detail or source. Invalidate cached pixels and force a tip refresh on toggle or language change even if order is unchanged. Do not rewrite board entries or extend deadlines.
- **Platforms.** Windows supports all surfaces. macOS applies the preference to its status tip. Linux runs the same projection with no tray output. Leave the existing fixed-message filters in place on every host.
- **Privacy and footprint.** Reduces visible information without adding storage, transport or content parsing. This controls presentation only.
- **Verify.** Feed synthetic sentinel source and detail values and assert neither appears in any projected string. Cover native permission, idle, muted, hidden and expired states. Manually switch modes mid-event, inspect the tip and preview, and verify the original expiry still wins.
- **Effort / risk.** Medium / Medium.

#### 4. Keyboard placement

Set a precise custom home without a modifier drag.

- **Codebase seam.** Pet offers only three bottom docks by keyboard. `src/position.rs::Monitor::save_drop` already stores a monitor and normalized center. `src/core/placement.rs::Home::new` restores it with size and work-area bounds.
- **UX and default.** Add a focusable **Move home** control beneath Pet → Home position. While focused, arrows move the saved center by 8 logical pixels, Shift+arrow by 1. Each step applies immediately. Tab leaves the control. Put the instructions in footer help. Stay on the selected monitor. No new global shortcut or preference.
- **Blueprint.** Route arrows only while this control has focus and no edit or shortcut recording is active. In core, offset the resolved home, never the transient dodge position. Scale and round once per step with a one-physical-pixel minimum. Clamp both axes using the same half-size math as Home. A blocked step preserves the preset. Otherwise save as a custom drop, re-anchor and apply the existing Dodge pause. Never force Show or animate the move.
- **Platforms.** Windows supplies monitor scale and calls `save_drop`. Keep the offset calculation in core. AppKit and X11 can already restore the resulting custom fractions in their reported work area at preview scale. They have no interactive editor yet.
- **Privacy and footprint.** Reuses existing placement data and save batching. No key monitoring outside the focused control, location history or new display identifiers.
- **Verify.** Test odd sizes, tiny areas, negative origins, fractional DPI, a blocked dock step and save/reload within one physical pixel. Test sidebar arrows and slider routing separately. Manually place the pet while dodging, hidden and under Reduced Motion, then reopen Settings and summon it.
- **Effort / risk.** Medium / Medium.

### Thoughtful Additions

#### 5. Clear the pointer without motion

Let people who prefer a stationary pet read and click the content beneath it.

- **Codebase seam.** `Motion::settle_home` stops travel for Reduced Motion. Click-through still leaves artwork over text. Permanent opacity changes also dim the pet when the pointer is elsewhere.
- **UX and default.** Add **Clear on hover** in Accessibility beside Pet opacity. Default `ClearOnHover = false`. When enabled and either Reduced Motion is effective or Dodge cursor is off, hide the pet and caption instantly while the pointer is inside the pet square. Restore when it leaves by 8 logical pixels, capped at the work area. Shift or Alt restores the pet for direct interaction on Windows. No fade or sound.
- **Blueprint.** Use a core helper with a one-bit latch and the current stationary rectangle. Keep testing the original square while hidden. On pointer loss, drag, modifier interaction, geometry change or disable, reset the latch. Re-evaluate after normal visibility gates. Skip only desktop drawing, leaving the timer, tray, activity deadlines and manual visibility untouched. Clear cached draw state so an unchanged rectangle repaints. Do not use the sleeping manual-hide branch.
- **Platforms.** Windows reuses `App::draw_pet` pointer and drag inputs. In `src/platform/portable.rs` sample the existing pointer on stationary ticks only when enabled, even when motion is held. AppKit and X11 have no drag override. If the pointer is unavailable, leave the pet visible. No new native hooks.
- **Privacy and footprint.** Current coordinates only, no tracking history or screen reads. Keep battery cadence. This is ordinary overlay hiding, identical on desktop and in a share.
- **Verify.** Test entry, edge jitter, exit, lost pointer, a changed rectangle and simultaneous fullscreen or manual hide. Assert no extra pointer request when disabled. Manually read text under a stationary Pip, start a modifier drag and check that an expired caption stays gone on return.
- **Effort / risk.** Medium / Medium.

#### 6. Steady bubble colors

Keep a long-running caption readable when an imported pet alternates between strongly colored frames.

- **Codebase seam.** The Settings theme already samples `book.idle()`. Windows `draw_pet` samples the displayed frame and `draw_caption` can rebuild the entire bubble when that color changes. The effect is most visible with While Active and Always Visible.
- **UX and default.** In Harnesses, show **Steady colors** directly beneath Bubble duration only for Bubbles. Replace the duration hint with this control and move its existing explanation to focus help. Default `SteadyBubbleColors = false` retains frame-following behavior. On uses one idle-frame color per loaded pet for all bubble states and matching preview swatches. Keep the choice while muted.
- **Blueprint.** Centralize sample selection alongside `src/core/sprite_color.rs::derive_palette`. Select lazily so steady mode skips current-frame sampling for bubbles. Use the existing theme fallback if idle has no sample. High Contrast bypasses both samples. Share the decision with dashboard preview and paint. Invalidate on pet reload, preference, theme or contrast change. Preserve text, expiry, DPI and pointer-position invalidations. Leave Follow Sprite theme behavior alone.
- **Platforms.** Windows renders the result. macOS and Linux load the shared setting without sampling or drawing new surfaces. Test selection in core so later native bubble renderers can reuse it.
- **Privacy and footprint.** Only already-decoded pet pixels are used. No desktop sampling, image copies or palette database.
- **Verify.** Use alternating red and blue frames with a fixed idle sample. Assert steady colors remain equal, default colors differ, transparent idle uses fallback and contrast overrides both. At fixed geometry and text, count one initial bubble render across repeated color changes in steady mode. Manually switch pets and contrast themes during a long bubble and inspect preview swatches and text.
- **Effort / risk.** Small / Low.

## Rejected / Anti-Features

- **Activity history, transcripts and per-thread timelines.** They accumulate sensitive context. Native hooks also lack turn IDs, so thread attribution would be unreliable.
- **Start hidden everywhere.** X11 lacks a tray recovery action and shortcuts default to unassigned. Revisit only after a reliable recovery path exists.
- **Invisible-to-recording mode.** Capture exclusion conflicts with screenshare visibility. Keep explicit Hide and best-effort screenshot suppression.
- **A second pet, sound packs and cloud reactions.** Dormant config fields do not justify more overlays, interruptions, accounts or runtime dependencies.

## Suggested Build Order

1. **Hidden reason** first. Lock down the existing visibility matrix before changing any drawing behavior.
2. **Native signal receipt** next. Establish a way to verify delivery with captions off.
3. **State-only captions** next. Cover every text surface and cache before changing bubble styling.
4. **Keyboard placement** next. Verify the stationary home rectangle across scales.
5. **Clear on hover** next. Reuse the placement fixtures and visibility matrix to verify restoration.
6. **Steady bubble colors** last. Recheck the combined Harnesses layout and caption cache with both caption preferences enabled.
