# Conformal UVs, timeline gestures, and native render jobs — 2026-11-11

Three agents owned separate UV, animation, and render files. The coordinator
integrated shared commands, generated APIs, application lifecycle, examples,
and build verification. This is a development milestone; the overall roadmap
remains active.

## Source qualification

- Focused core: **228 passed / zero failed**, ten suites covering 141 unit,
  eight conformal, 26 neighboring UV, animation, asset, journal, digest,
  modeling, rendering, and lens checks. This is not a new full-core run.
  Log: `artifacts/core-conformal-drag-render-20261111.log`.
- Full native: **349 passed / 24 optional ignored**, including seven pointer
  timeline cases, two conformal lifecycle cases, and eight render-worker
  lifecycle cases. Log: `artifacts/native-conformal-drag-render-20261111.log`.
- Real GPU resource replacement: **one passed** on **NVIDIA GeForce RTX 3090 Ti
  / Vulkan**. Log: `artifacts/gpu-render-resource-conformal-20261111.log`.
  Renderer/shaders are unchanged; the preceding eleven-case GPU qualification
  remains historical evidence in its own report.
- Native schema **22**; registry **109 commands / 57 native actions / 166 entries**.
  Generated API parity and Rust formatting pass.
- New sync/async/generated Python, CLI, and MCP conformal tests pass. The
  curved-checker example verifies geometry preservation, undo/redo,
  Save/reopen, journal replay, assets, UV layout, and CPU rendering.

## Native runtime qualification

Debug executable workflows pass conformal unwrap across four input profiles,
timeline box/drag, and native background rendering. Existing UV, time-scaling,
depth-of-field and explicit-render-preview smokes also pass.

The combined box-then-immediate-drag workflow exposed a production row tooltip
intercepting the next marker press. Row tooltips are now suppressed while a
gesture is held or staged, retaining idle details. The exact pointer sequence
passes a new regression. Earlier failed diagnostic artifacts are retained.

The background-render workflow uses the actual renderer and native event loop,
requiring at least three App updates and two distinct partial row readings
before cancellation. It checks existing PNG bytes, scene/history preservation,
one bounded worker slot, actual completed PNG pixels, resource invalidation,
and failure recovery. The adjacent `.native-render-jobs.json` records real
observations. Gated unit tests also cover cancellation during PNG encoding,
panic/disconnect, no-clobber and owner-drop cleanup.

Progress and Cancel sit at the top of Properties before all pending-draft
branches, so opening a UV or animation draft cannot hide those controls.
The full native suite passes after this final placement adjustment.

The timeline capture uses the existing compact panel height. Enlarge the
timeline divider or scroll to inspect lower tracks. Scripted events and
captures do not establish native OS input, expert preset review, NVDA/Narrator,
or screen-reader speech.

## Release/package status

Release compilation and exact-binary runtime checks pass. Full release-backed
Python passes **366 / two skipped**; generated API parity passes. All seven
native runtime workflows and the conformal example pass, and captures were
inspected. Release CLI SHA-256:
`242682b57eed9ad40c97bd98951a99a5ca1bb21f9499450c537ed76d5e43927a`.
Release editor SHA-256:
`a808855e6016734d452193b6db30765fc87659805bff81f9bdf9e3583fd87245`.
The portable package is verified:
`artifacts/ezee-3d-0.1.0-dev-20261111-conformal-drag-render-jobs.zip`,
**34,256,331 bytes**, SHA-256
`d4c84bfe683e69f75aa972327d31bc67f465fc0e129540fa627fcf743e027fa3`.
Final authority is `artifacts/validation-conformal-drag-render-20261111.json`
and the fresh extraction reports under
`artifacts/verify-20261111-conformal-drag-render-jobs/`.

The package includes conformal source/result/checker/journal/layout,
timeline and background-render samples/captures, three demo launchers, and
human test steps. Fresh extraction verifies both executable hashes, all three
new launchers/copied artifacts, ready assets, complete replay of eleven schema22
journals (147 entries) with matching saved digests, agent snapshot/CLI equality,
the three new native workflows, and getting-started help. The extracted live
render observes three App updates and two distinct row readings, then cancels
at 48/256 rows; output, source/history, and worker-slot invariants pass.
Extracted captures were visually inspected. Workspace-root executables match
the verified manifest. Packaged documents retain their creation-time status;
these final external reports establish the completed verification boundary.

## Remaining scope

Conformal unwrap supports bounded complete mapped disk charts after existing
UV seams. Automatic seams, arbitrary topology, user pins, stronger distortion
optimization and optimal packing remain open. Timeline gestures retain staged
Apply/Save; clips, full dope-sheet editing and Bezier curves remain open. Native
still renders keep the existing CPU backend and committed snapshot semantics;
scene snapshot preparation and filesystem calls can delay worker cancellation.
Additional render backends, HDR/refraction, broader modeling qualification,
native input/accessibility, reference performance and public-alpha gates remain
open. No completion percentage is inferred from the checklist counts.
