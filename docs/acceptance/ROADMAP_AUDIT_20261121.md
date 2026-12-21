# Roadmap audit — 2026-11-21

This audit records the remaining public-alpha work after the native origin and
keymap/modeling-fixture slices. It is intentionally separate from the main
roadmap so the checklist remains the source of truth.

## Current counts

- The literal checklist contains **754 checked items and 201 open items**:
  **955 total, 78.95% checked**.
- Milestone 6 (Agent-ready alpha) has **6 of 7 items checked**. Its remaining
  item is publication of the versioned SDK, CLI, local bridge, and MCP adapter
  with a supported compatibility policy.
- Milestone 7 (Human-ready public alpha) has **0 of 4 release items checked**.
  The four rows are native keymap/workflow acceptance, onboarding/help/recovery
  and accessibility acceptance, expert workflow review, and versioned alpha
  publication.
- The practical engineering estimate is now **about 72% toward a dependable public alpha**. This is lower than the checklist percentage because the open
  rows are acceptance gates that require real Windows interaction, human review,
  support decisions, and publication evidence.

## What is now evidenced

- The native editor can switch among 3ds Max, Blender, and Maya profiles and
  routes simple profile-specific keys through the native keymap path.
- A clean Maya modeling replay has exercised bevel, extrude, inset, loop cut,
  and native undo on a fresh cube.
- Blender now has a completed native same-run Bevel → Extrude → Inset → Loop Cut
  replay with four-step Undo back to `8/6`; valid-edge real native `Ctrl+R` and
  `Ctrl+B` routing is also evidenced. 3ds Max now has the same-run four-operation
  ordering, but its remaining native Undo checkpoints have not yet been observed
  back to `8/6`.
- The agent path has typed commands, generated Python/CLI/MCP/reference surfaces,
  local bridge behavior, revision/draft guards, deterministic render checks,
  and recovery fixtures. One exact native human/agent sequence now also proves a
  visible pending draft, real `ui_busy`, stale `revision_conflict` recovery,
  second-client undo/redo, and journal replay with matching final digest.
  Evidence: `artifacts/native-cua-resume-20261128b/final-evidence.json`.
- Accessibility has synthetic focus/name semantics and operation-panel coverage.
  A bounded native keyboard-only pass is documented for the 2026-11-21 candidate
  line, observing visible focus moving through `+ Create`, `Undo`, `History`, and
  `Hints`, with `Enter` opening the Control hints panel without changing the
  fresh cube. Its recorded binary hash differs from the retained `target-next`
  fixture build, so the full traversal and an exact-build rerun remain open;
  NVDA/Narrator observation is also open.

## Recommended execution order

1. **Finish the clean three-profile fixture.**
   Complete the remaining 3ds Max native Undo checkpoints on the existing build,
   then record topology checkpoints, cancellation, undo, failed-save recovery,
   reopen, and profile identity in one build-bound report. Keep the roadmap checkbox
   open until all three presets pass the same acceptance protocol.
2. **Run the human-input accessibility slice.** Once the native fixture is stable,
   observe keyboard-only traversal and actual screen-reader output on the same
   build. Record names, roles, values, state changes, focus movement, and error/
   status announcements; synthetic tests do not substitute for this observation.
3. **Perform the three expert workflow reviews.** Use the same ten-minute task
   for Max, Blender, and Maya profiles, capture high-severity friction, and
   retest fixes against the exact build.
4. **Close measurable responsiveness/support gates.** Measure presented FPS,
   pointer-to-visible-change latency, interactive startup, edit latency, save
   responsiveness, and render progress at the user-visible boundary. Then
   document the minimum Windows/GPU/driver/memory support matrix.
5. **Publish the alpha package.** Freeze the versioned SDK/CLI/bridge/MCP
   compatibility policy, include sample projects and diagnostics, publish issue
   and security contacts, and run fresh extraction verification before checking
   the publication rows.

## Highest-value next slice

The immediate next slice is **native modifier-state diagnosis followed by one
clean three-profile modeling fixture**. It closes the largest uncertainty in
Milestone 7 and exercises the exact human surface the product promises. Work on
additional modeling breadth or cosmetic UI should wait until this acceptance
path is reliable, because the current blocker is semantic OS-input evidence,
not command-engine coverage.

## Source of truth

- `ROADMAP.md` — checklist and gates.
- `docs/acceptance/MODELING_FIXTURE_NATIVE_SMOKE_20261121.md` — current native
  fixture evidence.
- `docs/acceptance/KEYMAP_NATIVE_SMOKE_20261121.md` — profile/key smoke evidence.
- `docs/acceptance/V15_STATUS.md` — open acceptance and support gates.






## 3ds Max release preflight — 2026-11-28

A fresh `target-next` release-app preflight used valid isolated settings with the
`3ds Max` profile. The clean project was `8 vertices / 6 faces` with zero
modifiers. A native Loop Cut panel was opened and cancelled with Escape; the
committed mesh remained unchanged, and the app was then closed cleanly.

This confirms the exact release build and clean cancellation setup for the next
Max run. It is not a modeling-fixture pass: no operation was applied. The next
safe action is the full fresh-cube Bevel → Extrude → Inset → Loop Cut protocol,
followed by visible Undo checkpoints and an explicit treatment of selection-only
history entries. Evidence: `artifacts/native-max-resume-20261128/preflight-evidence.json`.

## Follow-up evidence — 2026-11-21

The remaining Max run now has same-session native evidence for all four geometry
steps and a visible return to the 8/6 base. The strict roadmap row remains open
because the history contains selection-only undo checkpoints between geometry
undos; the acceptance protocol still needs a decision or a cleaner replay that
proves one undo per applied modeling operation.

## Exact-build keyboard-only observation — 2026-11-21

A bounded native keyboard-only pass now exists for the target-next build. It
observed forward and reverse focus traversal, command-palette filtering and
activation, primitive-dialog cancellation, unchanged cube topology, and focus
recovery. The screen-reader gate remains open because no NVDA or Narrator
utterances were observed. Evidence is recorded in
`artifacts/native-keyboard-traversal-target-next-20261121.json`.

## Three-profile bounded keyboard evidence — 2026-11-21

The exact target-next build now has bounded keyboard-only observations for
3ds Max, Blender, and Maya: focus traversal, F3 command search, typed filtering,
Create activation, primitive-dialog focus, cancellation, and unchanged cube
state. This strengthens the native evidence but does not close the full
keyboard-only or screen-reader gates. Evidence is recorded in
`artifacts/native-keyboard-traversal-three-profiles-target-next-20261121.json`.

## Target-next native keyboard workflow extension — 2026-11-21

A bounded exact-build keyboard workflow has now covered the main focus cycle,
project save/reopen, failed-save recovery, and modifier-stack navigation in the
3ds Max profile. The run verified focus traversal through modeling, viewport,
object, modifier, material, and animation controls; F3 Create search and Escape
cancellation; save and reopen of
`artifacts/native-keyboard-workflow-target-next-20261121.ezee`; a structured
invalid-path save failure followed by recovery; and Bevel modifier insertion,
control traversal, and native Undo restoration to a clean `8 vertices / 6
faces` cube. Evidence is recorded in
`artifacts/native-keyboard-workflow-target-next-20261121.json`.

The keyboard-only, screen-reader, render-feedback, expert-review, and public
alpha gates remain open because this is bounded evidence rather than a complete
three-profile acceptance protocol.

## Three-profile keyboard workflow extension — 2026-11-21

The target-next native app now has bounded keyboard evidence across 3ds Max,
Blender, and Maya. Each profile was selected in the native UI, F3 Create search
was activated and cancelled with the cube unchanged, and Blender and Maya
completed keyboard save/reopen checks. Blender exposed the Bevel modifier menu
and parameter controls. Maya exposed its modifier stack after switching to
Object mode. The final canonical clean cube was reopened and the three profile
project files were verified to contain zero modifiers.

Evidence: `artifacts/native-keyboard-workflow-three-profiles-target-next-20261121.json`.

The full keyboard-only, screen-reader, render-feedback, human-agent conflict,
expert-review, and public-alpha gates remain open.

## Native render feedback extension — 2026-11-21

The exact target-next Maya profile now has stable native PNG render feedback:
user-visible `Rendering` status, a live `247/480 rows · Tracing` progress value,
`Render ready` completion, and a verified PNG output. A timed repeat completed
in `2898 ms` at `640x480` with `8 samples`. Evidence is recorded in
`artifacts/native-render-feedback-target-next-20261121.json`.

The broader performance/support gate remains open until viewport FPS, input
latency, edit latency, save responsiveness, and additional render cases are
measured on the reference machine.

## Corrected native performance probe — 2026-11-21

The opt-in native performance harness now waits for the asynchronous render
worker and validates the published `Render ready` state on a later UI frame.
Fresh debug and release target-next runs completed on the same reference host.
The release report records **733.3838 ms** first viewport completion, **3.0230
ms p95** warm viewport completion, **45.9420 ms median** Apply completion,
**116.5565 ms median** Save completion, and **12.8585 ms median** small render
viewport completion. Presentation FPS, OS input latency, and minimum support
requirements remain open. Evidence is in
`artifacts/native-performance-target-next-release-fixed-20261121.json`.

## Screen-reader host attempt — 2026-11-21

The host has Windows Narrator but no NVDA installation. A bounded Narrator
launch exposed only the startup dialog; no speech utterances or semantic
announcements were captured, and the Narrator window disappeared after the
prompt was dismissed. The result is recorded as `no-speech` in
`artifacts/native-screen-reader-attempt-target-next-20261121.json`.

The native screen-reader gate remains open because this does not establish a
user-completable NVDA/Narrator workflow.

## Reference host inventory — 2026-11-21

The target-next benchmark reports are bound to a documented reference host:
Windows 10 Pro 64-bit build 19045, Intel i9-10980XE (18C/36T), 63.71 GB RAM,
RTX 3090 Ti, NVIDIA driver 572.47, and Vulkan. The inventory is recorded in
`artifacts/reference-host-inventory-target-next-20261121.json`.

Minimum supported hardware, driver, OS, and backend requirements remain open.

## Native bridge draft-conflict evidence — 2026-11-28

The exact target-next release app passed the full one-run native sequence: a
pending native draft caused committed Python/MCP writes to return `ui_busy`,
reads and dry-runs remained available, a visible human Extrude advanced the
revision, the stale agent guard returned `revision_conflict`, a fresh guarded
commit succeeded, undo/redo restored the expected state, and the exported
16-entry journal replayed to the same revision and digest.
Evidence is recorded in
`artifacts/native-cua-resume-20261128b/final-evidence.json`.

This closes the one-run native parity row. It does not close three-profile
semantic equivalence, screen-reader, expert-review, support, or public-alpha
gates.
