# EZEE 3D Roadmap

## Asynchronous native performance probe and release measurement — 2026-11-21

- [x] Make the opt-in native performance probe wait for the asynchronous PNG
  render worker to publish completion before validating its output.
- [x] Run the corrected probe against the exact target-next debug binary with a
  64-side dense fixture, three repeats, and fresh artifact isolation.
- [x] Rebuild the existing target-next release binary with the corrected probe
  and bind a release measurement report to its exact binary.
- [x] Run the corrected release probe and record startup, dense viewport,
  preview, Apply, Save, and render-stage timings without claiming compositor
  presentation FPS.

The corrected benchmark reports are
`artifacts/native-performance-target-next-fixed-20261121.json` and
`artifacts/native-performance-target-next-release-fixed-20261121.json`.
Presentation FPS, pointer-to-visible-change latency, minimum hardware policy,
and the broader public-alpha performance gate remain open.

## Explicit object-origin placement — 2026-11-21

- [x] Add typed `scene.set_origin` with an explicit mesh-local pivot and
  atomic finite-value validation.
- [x] Preserve base and animated world-space geometry while moving mesh,
  shape-key, and authored transform data into the new local origin.
- [x] Reject modifier-bearing objects and invalid pivots without changing the
  scene, digest, or history.
- [x] Add the native **Origin to bounds center** control through the guarded
  typed command path for human users.
- [x] Regenerate Python/CLI/MCP/reference surfaces and verify the command with
  core, generated-contract, native-panel, build, and formatting checks. The
  registry is now **120 commands / 59 actions / 179 entries**.

The bounded native control covers the common bounds-center workflow. Arbitrary
agent/API pivots are supported; transform orientation and the remaining
transform-center modes stay open for a later slice.

## Animation action assignment � 2026-11-21

- [x] Add typed `animation.assign_action` to materialize a named action onto
  an object, replacing its transform and shape-key weight tracks atomically.
- [x] Remap action tracks from their single source object to the target object;
  match shape keys by stable ID or name, reject ambiguous/missing mappings,
  and keep the reusable action unchanged in the library.
- [x] Add a native **Assign to active** control to the Animation Library panel
  so human users can select an action and apply it to the active object through
  the same guarded command route.
- [x] Regenerate the typed Python/CLI/MCP/reference surfaces and verify the
  assignment through command execution, save/reopen, replay, generated parity,
  and the native animation-panel suite. The registry is now **119 commands /
  59 actions / 178 entries**.

Action capture, duplication, clips, and assignment now share one persisted
library contract. Editing action contents, multi-object actions, property tracks
inside actions, and full dope-sheet/curve editing remain open. Native OS-input,
screen-reader, expert preset, presented-FPS, supported-platform, and
public-alpha publication gates also remain open.

## Direct transforms for additional named UV sets � 2026-11-21

- [x] Add the typed `mesh.named_uv_transform` command with translation,
  rotation, scale, pivot, optional face scope, finite-value validation, and
  atomic publication for persisted named UV sets.
- [x] Preserve named-set seams and unrelated faces during transforms, reject
  unknown or unmapped selections without changing the mesh or history, and
  cover the operation with core execution and atomicity tests (**8/8 focused
  tests** across the named-UV and command suites).
- [x] Regenerate the Python, CLI, MCP, schema, registry, and reference
  surfaces from the rebuilt binary. The generator check and Python registry
  contract suite pass (**6/6**); the registry is now **118 commands / 59
  actions / 177 entries**.
- [x] Add native UV Layout fields for named-set translation, rotation, scale,
  pivot, and an **Apply named-set transform** action through the guarded typed
  command executor. Focused native UV coverage remains **29/29**.

Additional named UV sets now have both agent/API and first native transform
coverage. Direct per-corner editing, richer per-set seam policy, native set
selection visualization, and the native OS-input, screen-reader, expert
preset, presented-FPS, supported-platform, and public-alpha publication gates
remain open. The engineering estimate remains roughly **70% toward a
dependable first public alpha**, with **80�85% of core functionality
implemented**; this slice closes one feature gap but does not close the
remaining acceptance gates.

## Native animation-library and named-UV controls — 2026-11-14

- [x] Add a native Animation Library section to the timeline. Humans can
  capture the active object's authored transform/shape-key tracks as a named
  `AnimationAction`, duplicate an existing action, and create a bounded
  `AnimationClip` with editable frame mapping and loop behavior.
- [x] Add native Named UV Sets controls to the UV Layout panel. Humans can
  inspect persisted set/face/seam counts, copy the current UV0 layout into a
  named set, replace it, and clear a selected set through the typed commands.
- [x] Keep both panels on the guarded native command route; no editor-only
  persistence path was introduced. Focused native animation coverage passes
  **41/41** and UV coverage passes **29/29**; `cargo check -p ezee-app` and
  targeted rustfmt checks pass.

The controls were intentionally a first human authoring surface. Editing the
contents of an existing action remained future work at this milestone; named-UV
transforms and action assignment are covered by later slices. Native
OS-input, screen-reader, expert preset, presented-FPS, supported-platform, and
public-alpha publication gates remain open.

## Animation clips, named UV sets, generated contracts, and aggregate core verification — 2026-11-14

- [x] Persist named `AnimationAction` tracks for transforms and shape-key
  weights, add named `AnimationClip` frame mapping with clamp/loop behavior,
  duplicate actions independently, and validate deterministic evaluation.
  Focused coverage: **4/4** animation-clip integration tests.
- [x] Persist additional named UV sets with per-face corner values and
  per-set seam tables, reserved-name validation, atomic set/clear/update
  operations, legacy schema compatibility, and topology pruning/inheritance.
  Focused coverage: **5/5** named-UV integration tests; the aggregate core
  suite also covers the existing UV0 seam contract.
- [x] Regenerate the typed Python command/action facades and command,
  registry, and MCP references from the rebuilt target binary. The generator
  check passes, and the current-binary contract suite passes **15/15**.
- [x] Expose the persisted animation library through `animation.add_action`,
  `animation.duplicate_action`, and `animation.add_clip`, and expose
  additional UV sets through `mesh.named_uv_set` and `mesh.named_uv_clear`.
  Command results, summary inspection, save/reopen, topology pruning, and
  journal replay are covered by the shared generated surfaces.
- [x] Repair the persisted-seam effects on conformal-unwrap identity checks
  and refresh deterministic modeling-fixture digest checkpoints. The current
  affected core suites pass **52/52** (animation, command-log, named-UV, UV,
  and conformal-UV coverage); the prior aggregate core baseline remains
  recorded below.

Animation clips and additional named UV sets now include shared typed
CLI/Python/MCP command exposure with generated schemas, registry entries, and
replay coverage. Native editor panels and human workflow acceptance for those
features remain open. The native
OS-input, screen-reader, expert preset, presented-FPS, supported-platform, and
public-alpha publication gates remain open.

## Accessibility focus, benchmark contracts, and alpha-readiness package — 2026-11-14

- [x] Add keyboard focus semantics to the remaining modeling operation
  selectors, toggles, preview controls, and Loop Cut inputs while preserving
  guarded command routing.
- [x] Make the large-mesh viewport benchmark use validated explicit triangles,
  independent cold/warm cache deltas, source digests, and reproducible timing
  summaries. Keep the GPU benchmark's input/presentation boundary explicit.
- [x] Run the release GPU viewport benchmark on the validated 32/64/224-side
  fixtures. The 224-side case passes cache-reuse assertions at 11.6811 ms warm
  median / 12.3074 ms p95; presented FPS remains a separate open gate.
- [x] Synchronize generated command/action/MCP/reference surfaces and document
  deterministic read-only preflight and recovery for Codex-style and Claude
  Code-style agent workflows.
- [x] Run the full native suite (**469 passed / 24 ignored**), focused benchmark
  and operation-panel tests, Python contract tests (**84 passed**), formatting,
  registry generation check, and modifier taxonomy audit.
- [x] Build and freshly verify one release candidate:
  `artifacts/ezee-3d-0.1.0-dev-20261114-alpha-readiness.zip`.
  Archive SHA-256: `91291e5dc01e86bf6d83ada8df02e26cf954b285f20fc8bfd711686efd573895`.
  Fresh extraction verifies schema 22, registry 112/59/171, the bounded-deform
  example and replay, Simple Deform native smoke, launchers, and the getting-
  started guide. Evidence: `artifacts/verify alpha-readiness 20261114c` and
  `docs/acceptance/RELEASE_GATE_20261114_ALPHA_READINESS.md`.

The native OS-input and screen-reader observation remains open: the fresh
2026-11-14 capture retry exposed only window chrome and timed out again; see
[the observation record](docs/acceptance/NATIVE_INPUT_OBSERVATION_20261114.md).
Expert preset review,
presentation FPS, interactive responsiveness, supported-platform policy, and
public-alpha publication remain open.

## Registry contracts, persisted UV0 seams, and release policy — 2026-11-14

- [x] Persist a canonical `Mesh.uv0_seams` edge table with serde defaults,
  deterministic reconstruction for older schema-22 files, topology pruning,
  and chart connectivity that honors explicit seams. Native exposure and richer
  per-set policy controls remain open.
- [x] Keep the seam table atomic across UV set/project/transform/pack/unwrap/
  clear operations, attach and modifier evaluation, save/reopen, and failed
  malformed-UV inputs. Focused core tests pass **9 unit / 26 integration**.
- [x] Derive CLI help registry counts from the shared command/native-action
  declarations and add deterministic contract tests for help, combined
  schemas, permissions, result envelopes, and named discovery parity (**3/3**).
- [x] Regenerate the checked-in Python command/action facades and command,
  registry, and MCP references from the current CLI registry; the generator
  check passes.
- [x] Add shared semantic names and focus outlines to component-transform
  World/Local controls, numeric fields, custom-pivot controls, and Apply/Reset
  actions. The focused operation-panel suite passes **55/55**.
- [x] Adopt evidence-based decisions for the Windows candidate platform floor,
  scene-linear color contract, editable/renderable topology boundary, and
  local crash/log-redaction policy. These decisions do not close native OS,
  screen-reader, expert, performance, support, or public-alpha acceptance.

The current candidate package was intentionally not rebuilt for this
documentation/API/UV slice; verification uses the serialized `target-next`
build cache and does not create another ZIP or extraction.

## Surface snapping, bounded deformation and modifier discovery — 2026-11-14

Three separately owned implementation lanes are integrated. Cargo runs serially
against the existing I: cache; this milestone adds no intermediate build ZIPs.

- [x] Add optional source-face snapping for constrained axis/plane Move, with
  perspective-correct witnesses, clipping/occlusion, moving-source exclusions,
  captured settings and vertex → edge → surface → grid → increment priority.
- [x] Add object-local Simple Deform limits and smooth falloff, correctable
  native drafts, atomic Update/Save/history, and consistent sync/async Python,
  generated CLI and MCP contracts. Preserve legacy default bytes and digests.
- [x] Group Add Modifier by registry purpose metadata with familiar search
  aliases, named keyboard controls, explicit Boolean operand configuration and
  guarded creation through the existing editor commands.
- [x] Pass 149 core library tests, 16 Freeze tests, 467 native tests / 24
  ignored and 415 Python tests / two skipped. Generated API parity and the
  17-case modifier taxonomy audit self-test pass. The bounded example saves,
  reopens, replays and renders while retaining the source cage.
- [x] Pass the optimized workspace build, all eleven native runtime workflows
  (16 surface / 72 deformation / 36 modifier-route cases), preference restart,
  and actual live native Python bridge checks. Inspect release captures.
- [x] Package and freshly verify one Windows candidate with the new examples;
  retain the verified previous build. Candidate:
  `artifacts/ezee-3d-0.1.0-dev-20261114-surface-bounded-modifiers.zip`.
  Fresh extraction verifies 736 files, 37 sample hashes, 19 journals / 249
  entries, all 11 native workflows, the live bridge, and the getting-started
  launcher. Evidence: `artifacts/validation-surface-bounded-modifiers-20261114.json`.

The overall roadmap remains active. Synthetic egui and GPU workflows do not
prove Windows input, screen-reader speech or expert DCC acceptance. The
previous verified package remains
`artifacts/ezee-3d-0.1.0-dev-20261111-boolean-edge-prefs.zip` as fallback.

## Edge snapping, saved snap preferences and Boolean geometry — 2026-11-11

Three agents implemented separate native edge-snap, native preferences and core
Boolean lanes. Shared editor/agent integration and debug/release workflows pass.
The coordinator ran Cargo serially and reused the existing I: cache. One
portable candidate passes fresh verification; the preceding build is retained.

- [x] Add visible source-edge targets for constrained axis/plane Move with
  perspective-correct points, stable edge IDs, clipping/occlusion, captured
  settings, vertex/edge/grid priority and guarded history.
- [x] Persist increment/grid/vertex/edge preferences across restarts, preserving
  legacy settings, keyboard controls, atomic saves and explicit error feedback.
- [x] Fix actual generalized Boolean geometry refusals and verify accepted
  concave/disconnected/rotated results against independent geometry oracles.
  Add the live scene modifier, native settings/stack controls, shared Python/CLI/
  MCP access and dependency-aware transform previews. Debug native and actual
  live-editor bridge and freshly extracted package workflows pass.
- [x] Verify native gestures and restart behavior, legacy geometry/interchange,
  Python/CLI/MCP contracts, history and replay using the integrated source.
- [x] Deliver one verified portable candidate after source/release verification;
  retain the previous verified fallback and avoid intermediate package copies.

Source checks pass **315 core tests across 20 suites**, with a final overlapping
**144 library / 10 transform-channel / 16 Freeze** run after the last guard.
Full native checks pass **449 / 24 ignored**, and Python passes **409 / two
skipped** against both debug and release. Both builds, generated API parity,
formatting, eight native workflows per configuration and actual live native
Python bridge workflows pass. Release captures were inspected. Twelve legacy
comparisons retain exact glTF/GLB/PNG bytes, metadata, scene and history.
Schema **22**, registry **112 commands / 59 actions / 171 entries**. Fresh
extraction verifies all **716 files**, **26 sample hashes**, **18 journals /
218 entries**, SDK/examples, eight shipped Boolean tests, launcher help,
snapshot parity, eight native workflows and actual live native bridge edits.
Extracted captures were inspected; all package bytes remain unchanged after
execution and workspace binaries match. Build:
`artifacts/ezee-3d-0.1.0-dev-20261111-boolean-edge-prefs.zip`
(37,200,452 bytes), SHA-256
`8ba722d9b83913d3b36f54c78e5f736ab90d356ba7d46e306a267b79f217b149`.
Evidence: `artifacts/validation-boolean-edge-prefs-20261111.json` and
`docs/acceptance/RELEASE_GATE_20261111_BOOLEAN_EDGE_PREFS_REPORT.md`.
Packaged documents retain creation-time pending status; these external records
establish delivery. The overall roadmap remains active.

## Native export, absolute grid snapping, and editable morph import — 2026-11-11

Three agents implemented separate native export, native snapping, and core
interchange files. Shared editor/SDK integration, source verification and fresh
package verification pass. The coordinator ran Cargo serially and reused the
existing I: build cache.

- [x] Add a discoverable native glTF/GLB Export panel with named keyboard
  controls, committed-scene background work, explicit destination replacement,
  cancellation, stale-result protection, and visible counts/warnings.
- [x] Add absolute world-grid snapping for axis/plane Move, including rotated
  Local component constraints, captured settings, vertex/increment priority,
  exact numeric inputs, cancellation, Auto-key, and one-step history.
- [x] Import editable additive glTF/GLB POSITION morph targets, node/mesh
  default weights and STEP/LINEAR weight tracks alongside transforms; preserve
  overlapping contributions and reject unsupported data explicitly.
- [x] Verify legacy scene/journal/export/render behavior, new native gestures
  and export safeguards, Python/CLI/MCP paths, and save/reopen/history/replay.
- [x] Build and deliver a verified Windows candidate while retaining the
  previous verified build and avoiding intermediate package/extraction copies.

Source checks pass **94 focused core**, **413 native / 24 ignored**, and
**401 Python / two skipped** against both debug and release executables.
Generated API parity, formatting, both workspace builds, seven debug/release
native workflows and release sample generation pass. Release captures were
inspected. Legacy glTF, PNG and PNG metadata byte parity passes. Schema **22**,
registry **111 commands / 58 actions / 169 entries**. Fresh extraction verifies
all **695 files**, **17 sample hashes**, **17 journals / 213 entries**, examples,
SDK/CLI snapshot parity, four help launchers, seven native workflows and the
getting-started guide. Extracted captures were inspected; workspace executables
match. Build: `artifacts/ezee-3d-0.1.0-dev-20261111-export-grid-morph.zip`
(36,305,803 bytes), SHA-256
`a86c8cd584259e9edd8ee562fadbb763ba16ff6e4023429fa914c9b5d6bcec01`.
Evidence: `artifacts/validation-export-grid-morph-20261111.json` and
`docs/acceptance/RELEASE_GATE_20261111_EXPORT_GRID_MORPH_REPORT.md`.
Packaged documents retain creation-time pending status; these external records
establish completed verification. The overall roadmap remains active.

## GLB export, linear OpenEXR, and Move vertex snapping — 2026-11-11

Three agents implemented separate source lanes; the coordinator integrated and
verified the shared editor, CLI, sync/async Python, JSON-RPC and MCP behavior.

- [x] Binary GLB geometry/images with existing transforms, materials, cameras,
  lights and animation subset; standard HDR emissive-strength round trips.
- [x] True scene-linear RGB float32 OpenEXR stills, sequences and jobs, with
  progress/cancellation, atomic output and matching display previews.
- [x] Optional visible-source vertex snapping for axis/plane Move, with captured
  constraints, deterministic witnesses, World/Local components and four profiles.
- [x] Focused core **125**, full native **390 / 24 ignored**, full release Python
  **394 / two skipped**, generated API parity and formatting. All seven debug and
  release native workflows and both examples pass; captures were inspected.
- [x] Package and freshly verify the Windows build: `ezee-3d-0.1.0-dev-20261111-glb-exr-snap.zip`.
  All **16 journals / 211 entries**, eleven new sample hashes,
  independent GLB/EXR decoding, launchers, native workflows and snapshot parity pass.

Build: `artifacts/ezee-3d-0.1.0-dev-20261111-glb-exr-snap.zip` (36,100,590 bytes).
SHA-256: `e82ccb86966c9e8346f5b1e4bf5769c21599b8cdbdfb58cd9900c58c20ca671b`.
Schema **22**, registry **111 commands / 58 actions / 169 entries**. Workspace
executables match the verified package. Ordinary glTF bytes, PNG bytes and PNG
metadata match the prior release; HDR emission now uses the standard extension.
Evidence: `artifacts/validation-glb-exr-snap-20261111.json` and
`docs/acceptance/RELEASE_GATE_20261111_GLB_EXR_SNAP_REPORT.md`.
Packaged documents retain their creation-time candidate status; these external
records establish completed extraction verification. GPU/OS/reader acceptance,
glTF morph import, grid/edge/surface snapping and the overall roadmap remain open.

## GLB import, selective transforms, and Repeat Last — 2026-11-11

Three agents implemented GLB v2 import, selective Translation/Rotation/Scale
Freeze/Reset, and session-only Repeat Last Operation in separate source lanes.
The coordinator integrated the editor and shared sync/async Python/CLI/MCP API.
Repeat uses the current selection, previous successful Apply/Save values and
Shift+R across all four profiles, with one guarded undo transaction.

- [x] Strict GLB container/BIN validation, embedded images and the existing
  supported glTF scene subset; native import and source-independent replay.
- [x] All seven nonempty TRS masks, exact retained sampled channels, animation
  opt-ins and up to two editable XForm factors preserving the Freeze world pose.
- [x] Repeat Last capture, sanitized parameters, current selection, keymaps,
  guarded atomic publication, native search/menu and live agent access.
- [x] Focused core **210**, full native **372 / 24 ignored**, full release Python
  **388 / two skipped**, generated API parity and formatting. Seven debug and
  release native workflows, both SDK demos and five live Repeat bridge groups
  pass. Native captures were inspected. Registry **111/58/169**, schema **22**.
- [x] Build, package and freshly verify the portable Windows test build:
  `artifacts/ezee-3d-0.1.0-dev-20261111-glb-channels-repeat.zip`.

The ZIP is **35,456,244 bytes**, SHA-256
`f7399bfb3e99c94c8b8112ec89c6c72bc169d84cfb004b7113ae36a13624ebfc`.
Both executable hashes, new demos/launchers, all **15 journals / 196 entries**,
assets, snapshot parity, three extracted native workflows and getting-started
help pass. Extracted captures were inspected; workspace binaries match.
The replay harness stages the package's companion textures alongside temporary
journal bases; the first harness-only failure is retained with the evidence.
Build cache is on I: after G: space recovery; no source/cache deletion or move.
Evidence: `artifacts/validation-glb-channels-repeat-20261111.json` and
`docs/acceptance/RELEASE_GATE_20261111_GLB_CHANNELS_REPEAT_REPORT.md`.
Packaged documents retain creation-time status; these external records establish
the completed delivery. At that milestone, GLB export and glTF morph import
remained open; the overall roadmap is still active.

## Intersecting Knife, planar Move, and OBJ conversion — 2026-11-11

Three agents own separate implementation files; the coordinator owns shared
API/editor integration and runs Cargo jobs serially.

- [x] Extend convex planar Knife cuts with shared interior intersections,
  valid child regions, corner attributes, deterministic lineage, and atomic
  rejection of ambiguous or unrepresentable cuts. Preserve legacy noncrossing
  output. Arbitrary interior endpoints/concave faces remain open.
- [x] Add XY/XZ/YZ Move handles for objects/components with World/Local basis,
  fixed-start snapping, guarded preview/commit/cancel, and one history step.
- [x] Add explicit OBJ source units/up-axis conversion, numeric bounds reports,
  native controls, Python/async, CLI flags, protocol and MCP schemas. Preserve
  exact default geometry and source-independent journal replay.
- [x] Pass focused topology/import and native interaction tests; exercise new
  editor workflows and neighboring regression smokes. Verify generated APIs,
  schema/registry, Python integration, history, and existing journals.
  Source checks pass **196 core / one ignored**, **361 native / 24 ignored**,
  full release Python **375 / two skipped**, generated API parity, formatting,
  and all seven debug/release native workflows. Release captures were inspected.
  All thirteen freshly extracted journals (154 entries) replay exactly.
- [x] Build, package, and freshly verify a portable Windows test build with
  examples, launchers, captures, exact executable hashes, and acceptance report.

Latest verified build:
`artifacts/ezee-3d-0.1.0-dev-20261111-knife-planar-obj.zip`.
Both executable hashes, new samples/launchers, all thirteen journals, SDK
examples, agent snapshot parity, three extracted native workflows, and help
launcher pass. Extracted captures were inspected; workspace executables match.
Evidence: `artifacts/validation-knife-planar-obj-20261111.json` and
`docs/acceptance/RELEASE_GATE_20261111_KNIFE_PLANAR_OBJ_REPORT.md`.
The overall roadmap remains active.

## Conformal UVs, timeline gestures, and background renders — 2026-11-11

- [x] Flatten complete mapped disk charts with a bounded conformal solver;
  preserve seams, geometry, materials, and other charts. Expose the same
  command through native preview, Python, CLI, and MCP.
- [x] Add timeline box selection and pointer drag retiming with live preview,
  explicit Apply/Save, cancellation, collision guards, and one undo batch.
- [x] Run native still renders and PNG preparation in a worker, with visible
  progress, cancellation, stale-result guards, and atomic output publication.
- [x] Verify focused core **228**, full native **349 / 24 ignored**, full
  release-backed Python **366 / two skipped**, and GPU resource replacement.
  All three new native runtime workflows and four neighboring UV/animation/
  render smokes pass; captures were inspected. Schema **22**, registry
  **109 commands / 57 actions / 166 entries**; generated API/formatting pass.
- [x] Build and freshly verify the portable Windows test package:
  `artifacts/ezee-3d-0.1.0-dev-20261111-conformal-drag-render-jobs.zip`.
  Both executable hashes, new samples/launchers/textures/layout, all eleven
  journals (147 entries), agent snapshot, native workflows, and getting-started
  help pass. Extracted captures were inspected; workspace-root binaries match.
  Evidence: `artifacts/validation-conformal-drag-render-20261111.json` and
  `docs/acceptance/RELEASE_GATE_20261111_CONFORMAL_DRAG_RENDER_REPORT.md`.

## Knife paths, key time scaling, and depth of field — 2026-11-11

- [x] Implement explicit source-boundary Knife cuts and native staged path
  picking, with shared edge points, neighboring-face repair, corner/material
  propagation, deterministic lineage, and Python/CLI/MCP access. Arbitrary
  interior endpoints, crossing cuts, and concave-face cutting remain open.
- [x] Extend multi-key retiming with an explicit time pivot and positive or
  negative scale, preserving values/interpolation, stationary pivot keys,
  removal-footprint safety, collision guards, preview, Save, and atomic history.
  Full dope-sheet editing/clips remain open.
- [x] Implement deterministic thin-lens depth of field with saved aperture
  radius/focus distance, native camera controls, shared metadata, and CPU
  rendered-preview lens preservation. Zero aperture retains exact legacy pixels.
- [x] Pass **244 focused core tests / one ignored**: 141 unit, 17 render,
  five lens integration, three texture-alpha, 10 Knife, 32 neighboring topology,
  and 36 animation/asset/history/digest/modeling/schema checks.
  Schema-21 pinhole migration leaves disk bytes intact; schema 22 persists lens
  settings. Source registry is **108 commands / 57 actions / 165 entries**.
- [x] Pass full native **332 / 24 ignored**, including 33 animation tests and
  three Knife controller tests, and **11/11** real GPU regressions. Generated
  API parity and formatting pass. Preserve all 28 canonical modeling source
  and evaluated meshes and unchanged fixture command bytes after schema22.
- [x] Pass release-backed Python **363 / two skipped**, all three new native
  runtime workflows and four modeling/animation regression smokes; inspect
  captures and regenerate ten examples, including schema22 bundled journals.
- [x] Build and freshly verify the portable Windows package:
  `artifacts/ezee-3d-0.1.0-dev-20261111-knife-scale-dof.zip`. Both executable
  hashes, schema/registry, three new sample/launcher workflows, all ten bundled
  journal replays, agent snapshot, native smokes, and getting-started help
  pass. Extracted captures were inspected; workspace-root binaries match.
  Evidence: `artifacts/validation-knife-scale-dof-20261111.json` and
  `docs/acceptance/RELEASE_GATE_20261111_KNIFE_SCALE_DOF_REPORT.md`.

## Quadrangulate, multi-key retiming, and normal visualization — 2026-11-11

- [x] Add deterministic selected-triangle Quadrangulate with compatible planar
  quad pairing, corner/material/seam preservation, topology lineage, guarded
  native previews, and shared Python/CLI/MCP commands.
- [x] Extend the compact timeline with multi-key selection and explicit offset
  retiming across tracks. Preview before an atomic Apply/Save; preserve values
  and interpolation and reject collisions, invalid frames, and stale sources.
- [x] Add session-only face/corner normal visualization with world-unit length,
  explicit depth/X-ray behavior, evaluated/source-cage geometry, bounded cached
  drawing, and named keyboard-accessible controls.
- [x] Verify core **139 unit / 8 Quadrangulate / 39 neighboring tests** with one
  optional benchmark ignored, native **320 passed / 24 ignored**, animation
  **27/27**, full Python **359 passed / 2 skipped**, and **11/11** real GPU
  checks. Generated API parity and formatting pass. Registry **107/56/163**,
  schema **21**.
- [x] Inspect final release captures for Quadrangulate, multi-key retiming, and
  normals; rerun keyframe/property smoke checks after close-key safety guards.
  The modeling lifecycle matrix passes 56 cases across four profiles.
- [x] Build and freshly verify the portable Windows package:
  `artifacts/ezee-3d-0.1.0-dev-20261111-quadrangulate-retime-normals.zip`.
  Both executable hashes, registry/schema, bundled SDK example, all three new
  sample/launcher mappings, native smokes, and getting-started launcher pass.
  Workspace-root executables match. Evidence:
  `docs/acceptance/RELEASE_GATE_20261111_QUADRANGULATE_RETIME_NORMALS_REPORT.md`
  and `artifacts/validation-quadrangulate-retime-normals-20261111.json`.

## Intact UV island packing, key duplication, and face orientation — 2026-11-11

- [x] Add deterministic `mesh.uv_pack_islands` and native **Pack islands**
  drafts. Pack connected UV charts as intact units; reject partial charts,
  invalid padding, collapsed output, and changes to inferred seam continuity.
  Preserve source topology, nonselected/unmapped faces, history, and replay.
- [x] Add native duplication of committed transform, shape, and property keys
  to an explicit empty frame. Preserve source values/interpolation; guard
  collisions and stale sources, preview at the destination, and support
  Apply/Cancel/Save plus one-step undo/redo.
- [x] Add session-only **Face orientation** display, with blue fronts/red backs,
  opaque diagnostic depth, retained selection/source-cage overlays, named
  keyboard controls, and real GPU winding checks.
- [x] Integrate sync/async/generated Python, CLI, and MCP access for island
  packing; refresh the public registry to **106 commands / 55 actions /
  161 entries**, retaining project schema **21**.
- [x] Verify focused core **139 unit / 26 UV / 2 registry tests**, full native
  **303 passed / 21 ignored**, animation-panel **16/16**, **40/40** focused
  Python/API checks, and **9/9** real GPU display/rendering checks. Generated
  API verification and formatting pass.
- [x] Run the full Python suite against the release CLI: **355 passed /
  2 skipped**. Final native validation after layout/hue fixes passes
  **303 / 21 ignored**; both orientation GPU tests pass with the hue fix.
- [x] Run focused core/native/agent/GPU checks and inspect final release runtime
  captures for whole-island packing, transform/shape/property key duplication,
  and Face orientation. Regenerate all three new sample workflows with the
  release CLI; history, reopen, replay, assets, and rendering pass.
- [x] Build and freshly verify a Windows portable package containing this
  slice and the preceding selected-edge Connect / UV-corner / texture-alpha
  work: `artifacts/ezee-3d-0.1.0-dev-20261111-island-keys-orientation.zip`.
  Both binary hashes, schema/registry, bundled SDK workflows/assets, native UV
  smoke, and getting-started launcher pass. Workspace-root binaries match.
  Evidence: `docs/acceptance/RELEASE_GATE_20261111_ISLAND_KEYS_ORIENTATION_REPORT.md`
  and `artifacts/validation-island-keys-orientation-20261111.json`.

## Selected-edge Connect, texture alpha, and UV corners — 2026-11-11

- [x] Implement `mesh.connect_edges` for explicit interior/boundary edge sets,
  connected rings and disconnected selections, 1–64 cuts, and normalized slide.
  Preserve attributes, report split-edge/face lineage, triangulate endpoint
  faces without T-junctions, reject branching faces atomically, and select the
  inserted connecting edges. See `docs/MODELING_CONNECT.md`.
- [x] Add native **Connect selected edges...** controls and sync/async Python
  helpers. Focused real Python/generated-registry/MCP coverage passes **39/39**;
  the generated public registry is **105 commands / 55 actions / 160 entries**,
  with native project schema **21**.
- [x] Add `examples/interior_connect_model.py` with source/result/base projects,
  alternating material strips, journal replay, undo/redo, save/reopen, and PNG.
- [x] Integrate independent face-local UV corner selection and editing through
  staged `mesh.uv_set`, with pointer and numeric controls, keyboard access,
  seam preservation, and publication guards. Coincident handles remain
  independent by face ID/corner index; Apply/Save, Reset, history, and stale
  source checks share the guarded UV draft lifecycle. See
  `docs/TEXTURES_UV_FULL.md`.
- [x] Run the native suite: **294 passed / 19 optional tests ignored**. Scripted
  native modeling/profile smoke screenshots pass **52/52**, and UV corner/profile
  smoke passes **12/12**. These checks do not establish real OS input or
  screen-reader acceptance.
- [x] Integrate base-color texture alpha in CPU/GPU material visibility and
  shadows, including mode/factor/transmission behavior, reloads, repeated UVs,
  face slots, and bounded GPU storage with fallback/recovery. Final renderer
  validation passes **18/18 GPU tests** on RTX 3090 Ti/Vulkan and **26/26 focused
  core tests**. Opaque texture UV edits preserve shadow-cache reuse.
- [x] Run the complete Python suite: **351 passed / 2 skipped**. Generated API
  verification, final native **294 passed / 19 ignored**, and formatting pass.
- [x] Finish the complete core suite: **771 passed / 5 ignored**, including
  **139 unit tests**. Record the integrated source verification in
  `artifacts/validation-selected-connect-uv-corners-alpha-20261111.json`.
- [x] Build and verify the next Windows package. This slice ships in the
  superseding `20261111-island-keys-orientation` archive above, with registry
  **106/55/161**. The preceding `20261111-uv-blend-connect` package retains its
  historical **104/55/159** counts and hash.

## UV unwrap, material transparency, and boundary Connect — 2026-11-11

- [x] Add deterministic connected-chart UV projection to the native **Unwrap
  islands** draft with explicit selected/default-all scope, preview, Apply,
  Reset, Save, history, and stale-source guards. Curved-surface flattening,
  distortion optimization, persisted seam tables, and additional UV sets remain
  open. See `docs/TEXTURES_UV_FULL.md`.
- [x] Add explicit AlphaMask/Opaque/Blend material modes, bounded authored-alpha
  compositing and straight-through transmission, CPU shadow attenuation, a GPU
  blended pass, normal/height maps, and native material controls. Refraction
  and texture-alpha masking remain open. See `docs/RENDERING.md`.
- [x] Add deterministic `mesh.connect_boundary_edges` for exactly two compatible
  source boundary edges, including corner attributes, atomic validation,
  generated agent APIs, history, save/reopen, and replay. General interior-edge
  Connect, knife/cut, and quadrangulate remain open.
- [x] Update real Python registry/exhaustive-command coverage for **104 commands,
  55 native actions, and 159 entries**. The full Python suite passes **348 / 2
  skipped** and generated API verification passes.
- [x] Add `examples/connect_model.py` with source/result/base projects, command
  log, deterministic PNG, undo/redo, save/reopen, and replay verification.
- [x] Integrate native **Connect boundary edges...** preview/Apply/Cancel/Save
  controls and shared four-profile smoke coverage; focused native Connect
  tests pass **3/3**. See `docs/MODELING_CONNECT.md`.
- [x] Fix GPU Blend ordering with globally sorted camera-depth triangle draws,
  resolved per-face materials, and cache reuse. Regression-first GPU coverage
  verifies creation-order independence and camera reversal on RTX 3090 Ti/Vulkan;
  intersecting/cyclic transparent polygons remain outside the approximation.
- [x] Run the integrated native suite: **281 passed / 16 optional tests ignored**.
  Five focused GPU checks, six mesh-cache tests, generated APIs, and formatting
  also pass. The unchanged core suite has **755 passed / 5 ignored**.
- [x] Build and fresh-verify the Windows portable package
  `artifacts/ezee-3d-0.1.0-dev-20261111-uv-blend-connect.zip`. Both release binary
  hashes, schema/registry, shipped Connect workflow/assets/launcher, 48 native
  operation/profile smoke cases, and getting-started launcher pass. Evidence:
  `docs/acceptance/RELEASE_GATE_20261111_UV_BLEND_CONNECT_REPORT.md` and
  `artifacts/verify-20261111-uv-blend-connect/verification.json`.
- [ ] Continue real Windows input, screen-reader/expert acceptance, reference
  performance, and the original public-alpha release gates.

## Multi-object transforms, UV islands, workspace access, and agent integration — 2026-11-10

- [x] Make the workspace manager keyboard accessible: named AccessKit
  controls/values, visible focus, initial focus, Tab/Enter/Space traversal,
  owned Escape, and suppression of global modeling shortcuts. Three new
  regressions pass. See `docs/acceptance/WORKSPACE_LAYOUT_ACCESSIBILITY_REPORT.md`.
- [x] Expose `mesh.uv_pack_grid` through the native UV Layout panel with cell
  padding, selected-face scope, source/candidate preview, Apply/Reset, atomic
  Save, stale-source guards, and undo/redo. The native UV panel suite passes
  **7/7**, including two packing lifecycle/rollback tests. Persisted seam
  tables and additional UV sets remain open; bounded seam authoring, seam
  clearing, topology-aware core unwrap, and island rotation are covered by the
  staged controls.
- [x] Add seam-safe UV-island selection and translation to the native UV canvas.
  Islands follow shared source edges only when both endpoint UV pairs match;
  click, Shift-click, Ctrl-click, and drag stay in the staged `mesh.uv_transform`
  draft path. Focused UV coverage passes **12 tests / 1 GPU ignored**.
- [x] Add staged `Rotate island 90°` to the UV canvas. It uses finite island
  bounds as a deterministic pivot, accumulates quarter turns through the same
  `mesh.uv_transform` draft, and preserves unmapped/unselected faces.
  Focused UV coverage now passes **14 tests / 1 GPU ignored**.
- [x] Add arbitrary-angle rotation for a canvas-selected UV island. A finite
  entered angle uses the deterministic island bounds pivot and remains staged
  through guarded `mesh.uv_transform`; focused native UV coverage passes
  **13/13** after this addition.
- [x] Add bounded explicit seam authoring for selected interior edges. The
  staged `mesh.uv_set` update creates a deterministic UV discontinuity for the
  higher-ID incident face while preserving topology; boundary, duplicate,
  unmapped, empty, and already-separated selections reject atomically. A
  Bounded seam clearing is now available through the exact inverse
  `mesh.uv_set` contract; a separate persisted seam table remains open.
- [x] Add persisted `scene.transform_objects` with explicit final TRS updates,
  deterministic ordering, atomic validation, selection/focus preservation,
  undo/redo, save/reopen, command-log replay, generated Python/MCP/CLI parity,
  and native Move/Rotate/Scale routing for selected objects.
- [x] Add spatial Arrow-key navigation to the accessible axis widget. Directional
  focus skips empty grid cells and never activates a view accidentally; focused
  axis coverage passes **6/6**.
- [x] Run the integrated native suite: **275 passed / 14 GPU/benchmark ignored**
  after seam authoring, alpha masking, keymap context validation,
  arbitrary-angle UV rotation, bounded constant-environment IBL, and
  resource-recovery integration. The alpha-mask and direct parity GPU checks
  pass on RTX 3090 Ti/Vulkan.
  The complete core suite passes **756 tests / 5 ignored**, including **139 unit tests** and all
  enabled integration tests. Preserve canonical fixture digest checks while
  updating their expected values for persisted multi-object selection.
- [x] Add real Python/MCP/CLI parity tests for object selection, multi-object
  transforms, and UV packing; exhaustive registry coverage exercises the new
  command. The broader Python suite passes **348 tests / 2 skipped**;
  native acceptance tooling passes **68/68** with observer-supplied interaction
  and screen-reader evidence kept separate from real OS/NVDA/Narrator acceptance.
- [x] Build release CLI/native binaries and fresh-verify the Windows test
  package `artifacts/ezee-3d-0.1.0-dev-20261110-transforms-uv-islands-v6.zip`: binary
  hashes, schema **21**, registry **103/55/158**, sample assets, Python workflow,
  native UV preview, and getting-started launcher. See
  `docs/acceptance/RELEASE_GATE_20261110_TRANSFORMS_UV_ISLANDS_REPORT.md` and
  the adjacent checksum.
- [ ] Continue the full UV editor (persisted seam tables and additional UV
  sets), refraction and texture-alpha masking,
  real OS input/screen-reader/expert acceptance, HDR IBL and exact reflection
  parity, and the original release gates.

## Workspace layout, multi-object selection, preselection, and UV foundation — 2026-11-07

- [x] Add persisted human-facing workspace layouts. Modeling, Animation, and
  Focused defaults are available through the native workspace selector; panel
  visibility, outliner/properties widths, and timeline height can be edited,
  reset, saved, loaded, and backed up atomically. The layout is session/UI
  state and does not enter the scene digest or command history. See
  `docs/WORKSPACE_LAYOUTS.md`.
- [x] Add a persisted object selection set alongside the active-object focus.
  `scene.select_objects` supports deterministic replace/add/subtract semantics,
  atomic ID validation, undo/redo, save/reopen, digest, and command-log replay.
  Native outliner and object-mode box selection use the same model. Component
  editing remains active-object scoped; object-mode Move/Rotate/Scale now use
  the selected-object batch path. See
  `docs/MODELING_SELECTION_MULTI_OBJECT.md`.
- [x] Add session-local preselection feedback for object, vertex, edge, and
  face targets. Hover candidates are guarded by project, revision, camera, and
  clipping fingerprints; hidden, stale, inactive, and editing-blocked targets
  report deterministic reasons without mutating scene/history state. Face and
  edge candidates receive distinct cyan viewport feedback. See
  `docs/acceptance/PRESELECTION_FEEDBACK_REPORT.md`.
- [x] Add deterministic core UV grid packing through
  `Mesh::pack_uv0_grid(face_ids, padding)`. Stable source-ID ordering, aspect
  preservation, seam preservation, partial mapped-face packing, strict input
  validation, and atomic updates are covered. Persisted `mesh.uv_pack_grid` command wiring, core command metadata, and
  undoable scene lifecycle are covered; generated Python/MCP/CLI/reference
  surfaces are synchronized from the rebuilt CLI, and an interactive UV editor
  remains follow-up work. See
  `docs/TEXTURES_UV_FULL.md`.
- [x] Focused lane validation passes: multi-object core **3/3**, preselection
  and viewport coverage **44 passed / 10 GPU ignored**, and UV coverage
  **16/16**. The integrated app check, formatting, and generated API
  regeneration pass; full-suite validation and the next Windows package remain
  integration-gate work.

## Rendered preview and advanced selection slice — 2026-11-07

- [x] Add a session-local **Rendered Preview** viewport mode backed by the
  immutable core CPU ray tracer. Include saved PBR materials, textures,
  lights, animation frame, camera projection, asynchronous work, stale-job
  cancellation, a 150 ms settle debounce, bounded 512 px tracing, status
  feedback, repaint signaling, and AccessKit labels. Component/source-cage
  drafts and X-ray/cavity effects intentionally fall back to Material Preview
  until a composited traced-overlay path exists. See
  `docs/acceptance/VIEWPORT_DISPLAY_MODES_REPORT.md`.
- [x] Add crossing box selection for vertex, edge, and face modes. Vertex
  points remain contained by the rectangle; edges use segment intersection;
  faces use polygon overlap. Replace, Shift-add, Ctrl-subtract,
  visible/select-through, stale-state cancellation, and one undoable commit
  are covered across Max, Blender, Maya, and EZEE profiles. The current scene
  still has one active object, so object-mode selection remains single-object.
  See `docs/MODELING_SELECTION_CROSSING.md`.
- [x] Add continuous paint selection with a swept brush path, cancellation,
  visibility filtering, add/subtract, and one undoable stroke. `P` is exposed
  in all four profiles and the action catalog.
- [x] Add typed `selection.shortest_path` for exactly two matching vertex or
  edge endpoints. It uses deterministic minimum-hop source-graph BFS with
  canonical-ID tie-breaking, reversal-invariant edge references, atomic
  failure, dry-run, undo/redo, save/reopen, and journal replay. It is not a
  geometric-distance or face/multi-object path solver. See
  `docs/MODELING_SELECTION_SHORTEST_PATH.md`.
- [x] Add `ui.crossing_selection` (`Shift+X`) and `ui.shortest_path` (`Shift+P`)
  native actions, generated Python/MCP/CLI metadata, and all-profile preset
  bindings.
- [x] Finish full release validation: the release CLI and native app build,
  generated-surface checks, Python/MCP registry expectations, full native and
  Python suites, and fresh Windows archive extraction all pass. The target
  registry is **100 commands, 55 actions, and 155 total entries**. Native
  validation is **247 passed / 10 GPU tests ignored**; focused core validation
  is **139 unit + 14 render + 10 shortest-path tests passed**; Python is
  **296 cases: 294 passed / 2 skipped**. The Windows package includes the
  runnable binaries and this milestone's documentation; the adjacent SHA-256
  file and fresh-extraction `verification.json` identify the delivered build.

## X-ray, paint selection, and destructive mirror slice — 2026-11-07

- [x] Add session-local X-ray and cavity/outline viewport effects with
  dedicated render paths, topology lines, accessible controls, and scene
  digest/history immutability. Wireframe, Solid, Material Preview, X-ray, and
  Cavity are available in this slice; the subsequent milestone above adds
  rendered preview.
- [x] Add continuous paint selection for vertex, edge, and face modes. The
  fixed-radius swept brush supports replace, Shift-add, Ctrl-subtract,
  visible-only/select-through filtering, stale viewport cancellation, and one
  undoable commit per stroke. Each Max, Blender, Maya, and EZEE profile exposes
  `P` and the command palette exposes Paint select. See
  `docs/MODELING_SELECTION_PAINT.md`.
- [x] Add typed destructive `mesh.mirror` with object-local X/Y/Z axes,
  bisect, clipping, merge, merge distance, topology reporting, atomic guards,
  selection, undo/redo, Python convenience helpers, and generated agent
  surfaces. Focused core coverage passes **6/6**; the public registry now
  exposes **99 commands, 53 actions, and 152 total entries**. See
  `docs/MODELING_MIRROR.md`.
- [x] Run the integrated validation slice: native app **235 passed, 10 GPU
  tests ignored**; Python registry/MCP/client **36/36**; focused mirror core
  tests **6/6**; formatting, generated-surface, and Python compile checks pass.

## Selection feedback and human workflow slice — 2026-11-07

- [x] Add circular component selection for vertex, edge, and face modes with
  replace/Shift-add/Ctrl-subtract, visible/select-through filtering, crossing
  edge hits, cancellation guards, one-command commit, undo/redo, and all-four-
  profile egui coverage. Object mode remains click/box until multi-object
  selection exists. See `docs/MODELING_SELECTION_CIRCLE.md`.
- [x] Track a session-local active component from selection deltas. A uniquely
  added component becomes active even when its ID is lower than existing
  selection members; it remains active while selected, falls back
  deterministically on removal/bulk replacement, and is shown gold while other
  selected faces/edges/vertices retain their selection colors. Draw-cache
  invalidation covers active-only changes. See
  `docs/acceptance/ACTIVE_ELEMENT_FEEDBACK_REPORT.md`.
- [x] Add a read-only compact Operation history window with exact Undo/Redo
  labels and retained Control hints for toolbar hover/focus. The UI is
  session-local, bounded, accessible, and scene-digest preserving. See
  `docs/acceptance/HISTORY_TOOLTIPS_REPORT.md`.
- [x] Add the Circle select native action and `C` component-mode binding to all
  Max, Blender, Maya, and EZEE presets; generated action discovery remains
  synchronized with the core action registry.

## Parallel human-workflow and normal-alignment slice — 2026-11-07

- [x] Add typed `mesh.align_normals` support across the Rust command engine,
  generated Python/CLI/MCP/reference surfaces, selection, and undo/redo. The
  operation aligns explicit source faces to a reference face, reverses winding
  and UV corner order when required, invalidates authored corner normals, and
  validates atomically. Focused core coverage passes **4/4**; the public
  registry now exposes **98 commands, 52 actions, and 150 total entries**.
- [x] Add bounded object-mode box/border selection through the existing active
  object path. Replace selects the frontmost enclosed object, an empty replace
  drag clears selection, and empty add/subtract drags are no-ops. Multi-object
  selection remains a planned follow-up until the scene model gains an object
  selection set. Focused native coverage passes **3/3**.
- [x] Add session-local viewport display modes: Wireframe, Solid neutral clay,
  and Material preview (the default PBR path). Each mode has an accessible
  control and does not mutate scene/history state. Focused viewport coverage
  passes **2/2**. See
  `docs/acceptance/VIEWPORT_DISPLAY_MODES_REPORT.md`.
- [x] Regenerate the typed Python, CLI, MCP, and registry reference surfaces
  from the rebuilt CLI; generated-output verification passes with **98/52/150**.
- [x] Build and fresh-verify the runnable Windows package for this milestone.
  Test artifact: `artifacts/ezee-3d-roadmap-20261107-selection-feedback-final2.zip`
  (SHA-256 `6fd60f556ff6b64abf44c5ba3db9a30255c45a3107789e925990bcd6247b992b`).
  Extraction verification passes with schema 21, registry 98/52/150, the
  packaged Python workflow, sample assets, and native smoke capture. Evidence:
  `artifacts/verify-roadmap-20261107-selection-feedback-final2/verification.json`.

## Normal recalculation, viewport overlays, and native-input audit — 2026-11-07

- [x] Add typed `mesh.recalculate_normals` support across the Rust command
  engine, generated Python/CLI/MCP/reference surfaces, and undo/redo. The
  attribute-only operation rebuilds deterministic area-weighted per-corner
  normals while preserving topology, UV0, selection, IDs, and allocator state;
  invalid meshes reject atomically. Focused core coverage passes **4/4** and
  the public registry now exposes **97 commands, 51 actions, and 148 total
  entries**. See `docs/MODELING_NORMALS.md`.
- [x] Add session-local viewport overlay controls for the bounded floor guide,
  minor XY grid, and red/green origin axes. Each guide has an accessible
  checkbox label, independent visibility, and no scene/history mutation; the
  focused overlay coverage passes **2/2** and the full native app target passes
  **217/217** with 10 GPU tests ignored. See
  `docs/acceptance/VIEWPORT_OVERLAYS_REPORT.md`.
- [x] Run a real Windows native-input delivery audit against the current app.
  The recorder found a visible foreground process and dispatched one explicit
  `Esc` packet successfully. The seven semantic workflow rows remain
  `not-run`, so `native_os_input_verified` and the release gate correctly stay
  false/open. See `docs/acceptance/NATIVE_OS_INPUT_AUDIT_20261107.md`.
- [x] Build and verify the combined Windows package containing the 97-command
  CLI and overlay-enabled native app. The archive is
  `artifacts/ezee-3d-roadmap-20261107-normals-overlays-final2.zip` with SHA-256
  `54c257a93ed375b05c8a214fee8980608eeb038f35f3a0c35899620cd03855f3`;
  standard verification passed with schema 21, registry 97/51/148, the
  packaged Python example, and native smoke capture.
- [ ] Continue native semantic workflow observation, reader acceptance,
  broader modeling command coverage, and Boolean qualification/publication.

## Accessibility, normal editing, and seeded modeling invariants — 2026-11-07

- [x] Complete the compact viewport axis widget's accessibility surface. The
  Top/Bottom/Front/Back/Left/Right/User intents now expose descriptive
  AccessKit labels and Button roles, share a visible focus outline, and accept
  Enter/Space activation with deterministic Tab traversal. Focused native
  coverage passes **5/5**, including camera-immutability assertions; see
  `docs/acceptance/VIEWPORT_AXIS_WIDGET_REPORT.md`.
- [x] Add typed `mesh.flip_normals` support across the Rust command engine,
  generated registry, Python/CLI/MCP surfaces, and undo/redo. The operation
  reverses face winding and UV corner order, clears derived corner normals,
  preserves IDs and allocator state, and rejects partial shared-region flips
  atomically. Focused core coverage passes **5/5**; the public registry now
  exposes **96 commands, 51 actions, and 147 total entries**. See
  `docs/MODELING_NORMALS.md`.
- [x] Run the seeded modeling-invariant campaign for bevel, inset, extrude,
  and loop cut across seeds `20261107`, `20261108`, and `20261109`. The
  campaign records **12 successful edits** and **12 invalid atomic-draft
  checks**, then verifies topology/finite positions/selection/diagnostics,
  save/reopen digest parity, and command-log replay parity. The focused
  integration set passes **37 tests** and the complete Python suite passes
  **335 tests with 2 skipped**; see
  `docs/acceptance/MODELING_SEEDED_INVARIANTS.md`.
- [x] Build and verify the refreshed Windows package with the integrated
  binaries, registry, packaged example, and native smoke capture. The package
  is `artifacts/ezee-3d-roadmap-20261107-modeling-next.zip` with SHA-256
  `b1af28033afbdb8183661f99c444dfe5918d381201d2bd5f02bc7b9429e05a1c`.
- [ ] Continue the next roadmap slice: native OS input and reader acceptance,
  broader modeling command coverage, and Boolean qualification/publication.

## Viewport orientation, mouse profiles, and extrude-to-target — 2026-11-07

- [x] Add a compact clickable viewport axis widget with Top, Bottom, Front,
  Back, Left, Right, and User intents. The widget returns an intent to the
  existing named-view path, so clicks do not mutate the camera directly or
  create history entries. Layout, hit targets, and no-mutation behavior pass
  focused app tests **2/2**; see
  `docs/acceptance/VIEWPORT_AXIS_WIDGET_REPORT.md`.
- [x] Add portable mouse-navigation mappings alongside keyboard profiles.
  Max, Blender, Maya, and EZEE presets resolve to Orbit/Pan gestures with
  selectable buttons, Ctrl/Shift/Alt modifiers, and wheel inversion. Custom
  mappings validate atomically, round-trip through JSON/session overrides, and
  leave keyboard bindings unchanged. Focused app tests pass **2/2**; see
  `docs/acceptance/KEYMAP_MOUSE_NAVIGATION_REPORT.md` and `docs/KEYMAPS.md`.
- [x] Add `mesh.extrude_to_target` for one planar face and an object-local
  target point. The command projects the target onto the face normal,
  preserves topology/material/UV propagation, and rejects non-finite,
  tangential, or non-planar requests atomically. Focused core tests pass
  **2/2**; generated Rust/Python/MCP/reference surfaces are synchronized. See
  `docs/MODELING_EXTRUDE_TO_TARGET.md`.
- [x] Re-run the integration boundary after the three parallel lanes: core
  check, CLI build, formatting, targeted Clippy, focused app/core tests, the
  generated-command check, and the complete Python suite (**334 passed, 2
  skipped**). The full native app target passes **212/212** with 10 GPU tests
  ignored on this host. A verified Windows package is available at
  `artifacts/ezee-3d-roadmap-20261107-windows-x64-final.zip` (SHA-256
  `fbf0ee0077b5e85448ce423caf50de5a30fa27c091a7acb86daa29d3458b4777`). The
  workspace build remains serialized because Cargo's shared target/cache state
  is not safe to update concurrently.
- [ ] Continue the next roadmap slice: human-facing axis-widget polish and
  accessibility navigation, broader modeling command coverage, and a clean
  packaged build after the next integrated feature set.

## Chair inset/bevel, camera scale recovery, and Rust/Python wire parity — 2026-11-07

- [x] Extend the simple-chair acceptance fixture with an inset central seat,
  raised cap, and explicit four-edge three-segment bevel. The source/evaluated
  mesh remains closed, support geometry and UVs are preserved, and the fixture
  passes Python, CLI, MCP, save/reopen, journal replay, and **12/12**
  pixel-identical render comparisons. Core geometry/history evidence passes
  **1/1** in `crates/ezee-core/tests/chair_inset_bevel.rs`; see
  `docs/MODELING_CHAIR_INSET_BEVEL.md` and `docs/MODELING_WORKFLOWS.md`.
- [x] Add session-local viewport Near/Far clipping controls, adaptive finite
  automatic planes, clipping-aware CPU picking, bounded wheel zoom, and
  Frame Selected/All recovery for very small or large scenes. Source-level
  coverage is six focused tests; see
  `docs/acceptance/VIEWPORT_CAMERA_CLIPPING_REPORT.md`. Focused app tests pass
  **6/6** and the app package check passes.
- [x] Make the Python/MCP propagation contract consume the actual Rust v1 wire
  shape while retaining the legacy Python fixture as an explicit separate
  format. Rust producer parity covers union/intersection/difference with exact
  schema, digest, proof-list, and hard-false gate checks; interval endpoints
  use bounded tolerance for observed compiler-dependent 1-ULP drift. Focused
  Rust evidence passes **1/1** and Python parity passes **27/27**; see
  `docs/acceptance/GENERAL_BOOLEAN_RUST_PYTHON_WIRE_PARITY_REPORT.md`.

## Bounded exact proofs, fixture volume checks, and proof-scope parity — 2026-11-06

- [x] Add exact integer-fixture predicate and construction-root evidence. A
  reduced `i128` oracle cross-checks adaptive `orient3d` signs, verifies an
  exact edge-plane root at `t = 1/3`, and checks event-ledger intervals remain
  finite, ordered, and enclosing. Focused proof: **3 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_exact_integer_proof.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_EXACT_INTEGER_PROOF_REPORT.md`.
- [x] Add an independent exact-coordinate fixture oracle for source volumes,
  union/intersection/difference identities, closed-edge incidence, repeated
  result/output digests, and f64/f32 feature witnesses. Focused audit: **2
  tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_exact_fixture_volume_output.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_EXACT_FIXTURE_VOLUME_OUTPUT_REPORT.md`.
- [x] Expose bounded proof scope to agents through strict Python/MCP metadata.
  It distinguishes integer-fixture predicate, construction-root, volume, and
  output evidence from still-open general gates; certification, publication,
  and mutation remain hard-false. Focused contract: **3 tests passed**.
- [x] Run formatting, focused Rust tests, targeted strict Clippy, Python tests,
  and bytecode compilation. Combined proof/parity checks pass **12/12**; the
  complete Python suite passes **312 passed, 2 skipped**.
- [ ] Extend bounded exact evidence to arbitrary persisted f32 inputs and
  independently certify the general predicate, root, topology, and output
  error path before enabling publication or transactional Apply.

## Independent propagation proof, scene binding, and cross-surface fixture — 2026-11-06

- [x] Add an independent interval proof audit that recomputes the aggregate
  bound from raw classification, construction, stitching, volume, and output
  witnesses without calling the production aggregate helper. It checks
  containment, monotonicity, operation paths, deterministic replay, sorted
  proof reasons, and hard-false gates. Focused audit: **2 tests passed**.
  Evidence: `crates/ezee-core/tests/boolean_independent_interval_proof.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_INDEPENDENT_INTERVAL_PROOF_REPORT.md`.
- [x] Bind the propagation envelope to the diagnostic Scene Apply preview and
  qualification bridge. Evidence and scene-guard drift refuse revalidation;
  candidate/output identities, sorted unavailable gates, and all mutation flags
  remain bound. Focused scene audit: **2 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_scene_propagation_envelope.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_SCENE_PROPAGATION_ENVELOPE_REPORT.md`.
- [x] Add a frozen JSON cross-surface fixture proving Python and MCP produce
  byte-equivalent propagation-envelope metadata, including five intervals,
  missing proofs, digest shape, and hard-false gates. Combined focused Python
  checks: **5 tests passed**; complete suite: **309 passed, 2 skipped**.
  Evidence: `python/tests/fixtures/propagation_envelope_v1.json` and
  `python/tests/test_propagation_envelope_cross_surface.py`.
- [x] Run formatting, focused Rust tests, targeted strict Clippy, Python tests,
  and bytecode compilation. The broad aggregate Rust test and all-target
  Clippy remain host-termination gates; certification/publication/mutation stay
  disabled.
- [ ] Obtain an independent certified propagated-error proof before enabling a
  publishable modifier or transactional Apply.

## Propagation envelope, output-envelope audit, and agent parity — 2026-11-06

- [x] Add a deterministic Rust propagation envelope that combines
  classification, construction, stitching, volume, and represented-output
  intervals with checked outward accumulation. It records sorted missing-proof
  reasons and keeps certification, publication, and mutation hard-false.
  Focused envelope: **2 tests passed**. Evidence:
  `crates/ezee-core/src/boolean_propagation_envelope.rs`,
  `crates/ezee-core/tests/boolean_propagation_envelope.rs`, and
  `docs/acceptance/GENERAL_BOOLEAN_PROPAGATION_ENVELOPE_REPORT.md`.
- [x] Add a full output-envelope audit across union, intersection, and ordered
  difference. It checks f64/f32 roundtrip, topology/embedding, separation,
  altitude/orientation, feature scans, provenance, budget, malformed, and
  overflow witnesses. Focused audit: **2 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_output_envelope_audit.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_OUTPUT_ENVELOPE_AUDIT_REPORT.md`.
- [x] Expose the propagation envelope through a strict read-only Python/MCP
  contract with five ordered intervals, missing proofs, deterministic identity,
  unavailable gates, and hard-false certification/publication/mutation. Focused
  Python contract: **3 tests passed**; complete Python suite: **309 passed, 2
  skipped**. Evidence: `python/ezee/propagation_contract.py`,
  `python/tests/test_propagation_contract.py`, and the
  `ezee_boolean_propagation_envelope` MCP tool.
- [x] Run formatting, locked workspace check, focused Rust tests, targeted
  strict Clippy, Python tests, and bytecode compilation. Broad all-target
  Clippy and aggregate Rust tests still terminate without a diagnostic on this
  host; no publication or mutation gate changes.
- [ ] Complete a rigorous, independently certified propagated-error proof before
  enabling a publishable modifier or transactional Apply.

## Classification/construction intervals and full Boolean qualification campaign — 2026-11-06

- [x] Add a public diagnostic classification-interval audit to the result
  boundary. It uses outward-rounded finite coordinate/decision bounds,
  operation-aware multipliers, deterministic digests, and refusal for invalid
  or overflowing witnesses. Certification, publication, and mutation remain
  false. Focused audit: **2 tests passed**. Evidence:
  `crates/ezee-core/src/boolean_result.rs`,
  `crates/ezee-core/tests/boolean_classification_interval_audit.rs`, and
  `docs/acceptance/GENERAL_BOOLEAN_CLASSIFICATION_INTERVAL_AUDIT_REPORT.md`.
- [x] Accumulate checked outward construction-error intervals across reused
  intersection events. Invalid, unordered, non-finite, and overflowing input
  refuses deterministically, and a failed tolerance check leaves the ledger
  unchanged. Source interval tests: **3 passed**; integration tests: **2
  passed**. Evidence:
  `crates/ezee-core/src/boolean_intersection.rs`,
  `crates/ezee-core/tests/boolean_construction_error_propagation.rs`, and
  `docs/acceptance/GENERAL_BOOLEAN_CONSTRUCTION_ERROR_PROPAGATION_REPORT.md`.
- [x] Add a deterministic full-surface campaign covering nine operation/scale
  cases, all five contact classes, rotated/concave/nested/disconnected/
  contained families, animated scene dependencies, cancellation, replay,
  source immutability, and restrictive budgets. Focused campaign: **5 tests
  passed**. Evidence:
  `crates/ezee-core/tests/boolean_full_qualification_campaign.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_FULL_QUALIFICATION_CAMPAIGN_REPORT.md`.
- [x] Run formatting, locked workspace check, focused tests, and targeted
  strict Clippy for all three lanes. The broad all-target Clippy and aggregate
  workspace test still terminate without a Rust diagnostic on this host; no
  publication or mutation gate changes.
- [ ] Complete rigorous propagated-error certification and only then consider
  enabling a publishable Boolean modifier or transactional scene Apply.

## Scene qualification bridge, Python evidence contract, and publication-gate audit — 2026-11-06

- [x] Bind the predicate/construction/contact/output evidence matrix to the
  diagnostic Scene Apply preview. The bridge binds matrix and scene-guard
  digests, reports sorted unavailable gates, detects evidence/scene drift, and
  hard-refuses Apply. Focused bridge: **2 tests passed**. Evidence:
  `crates/ezee-core/src/boolean_scene_qualification_bridge.rs`,
  `crates/ezee-core/tests/boolean_scene_qualification_bridge.rs`, and
  `docs/acceptance/GENERAL_BOOLEAN_SCENE_QUALIFICATION_BRIDGE_REPORT.md`.
- [x] Expose the qualification matrix through a strict Python/MCP contract for
  agents. It validates canonical domain evidence, complete-vs-qualified state,
  stable identity, unavailable gates, and hard-false publication/mutation.
  Focused Python contract: **3 tests passed**. Evidence:
  `python/ezee/qualification_contract.py`,
  `python/tests/test_qualification_contract.py`, and the
  `ezee_boolean_qualification_evidence` MCP tool.
- [x] Audit every Boolean operation and all 16 Apply-gate combinations. Any
  incomplete gate remains closed, and even an all-true diagnostic gate set
  returns MutationUnavailable without changing runtime state. Focused audit:
  **2 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_publication_gate_audit.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_PUBLICATION_GATE_AUDIT_REPORT.md`.
- [x] Re-run formatting, locked workspace check, and strict all-target Clippy
  after the exported scene bridge; all pass.
- [x] Run a clean aggregate workspace test after the host is free. Evidence: `docs/acceptance/AGGREGATE_WORKSPACE_TEST_20261201.md` and `artifacts/aggregate-workspace-test-20261201.log`.

## Python/MCP parity, qualification evidence, and sustained G7 resource campaign — 2026-11-06

- [x] Integrate the metadata-only modifier and human/agent dispatch contracts
  into the Python package and MCP adapter. Expose read-only
  `ezee_boolean_modifier_contract`, `ezee_interaction_dispatch`, and
  `ezee_agent_parity_schemas` tools with shared schemas; execution, publication,
  and mutation remain false. Focused Python parity: **5 tests passed**.
  Evidence: `python/ezee/mcp.py`, `python/ezee/__init__.py`, and
  `python/tests/test_mcp_agent_parity.py`.
- [x] Add a deterministic predicate/construction/contact/output qualification
  evidence matrix that distinguishes complete evidence from a qualified gate,
  records sorted failure reasons, and preserves false publication/mutation
  flags. Focused matrix: **2 tests passed**. Evidence:
  `crates/ezee-core/src/boolean_qualification_evidence.rs`,
  `crates/ezee-core/tests/boolean_qualification_evidence.rs`, and
  `docs/acceptance/GENERAL_BOOLEAN_QUALIFICATION_EVIDENCE_MATRIX_REPORT.md`.
- [x] Add a sustained, fixed-seed G7 resource campaign covering repeated
  bounded cases, deterministic replay, restrictive geometry/output/topology/
  sample budgets, cancellation precedence and retry, source immutability, and
  explicit campaign caps. Focused campaign: **4 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_g7_sustained_resource.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_G7_SUSTAINED_RESOURCE_REPORT.md`.
- [x] Run focused formatting, strict focused Clippy, Rust tests, Python tests,
  and Python bytecode compilation for the three lanes. The complete Python
  suite also passes **304 tests with 2 skips**.
- [x] Run a clean serialized aggregate workspace test. Evidence: `docs/acceptance/AGGREGATE_WORKSPACE_TEST_20261201.md` and `artifacts/aggregate-workspace-test-20261201.log`. Remaining qualification evidence and publication gates stay unchanged.

## Scene modifier binding, dispatch planning, and bounded G7 campaign — 2026-11-06

- [x] Bind the persisted modifier schema to the read-only scene preview with
  target-local dependency edges, deterministic binding/cache identity, frame
  invalidation, and world-space/missing/same-object refusal. Focused binding:
  **3 tests passed**. Evidence:
  `crates/ezee-core/src/boolean_modifier_scene.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_SCENE_MODIFIER_BINDING_REPORT.md`.
- [x] Add versioned metadata-only dispatch planning for Max, Blender, and Maya
  profiles, agent aliases, normalized hotkeys, ambiguous/conflicting input,
  and Preview/Apply/Reset/Cancel intents. Every plan remains execution- and
  mutation-disabled. Focused dispatch: **3 tests passed**. Evidence:
  `crates/ezee-core/src/interaction_dispatch.rs` and
  `docs/acceptance/INTERACTION_DISPATCH_PLANNING_REPORT.md`.
- [x] Add a fixed-seed, bounded G7 campaign over 24 extreme-scale and
  operation cases, malformed/non-finite meshes, cancellation, geometry caps,
  replay, panic capture, and source immutability. Focused campaign: **4 tests
  passed**. Evidence:
  `crates/ezee-core/tests/boolean_g7_fuzz_resource.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_G7_FUZZ_RESOURCE_REPORT.md`.
- [x] Focused scene/dispatch/G7 tests pass **3/3, 3/3, and 4/4**; formatting,
  locked workspace check, and strict all-target workspace Clippy pass.
- [x] Run a clean serialized workspace validation after the host's competing toolchain jobs stopped. Evidence: `docs/acceptance/AGGREGATE_WORKSPACE_TEST_20261201.md` and `artifacts/aggregate-workspace-test-20261201.log`; no other gate is changed.

## Qualification matrix, persisted modifier schema, and Apply foundation — 2026-11-06

- [x] Add a cross-layer qualification matrix covering predicate/contact
  classes, construction intervals, all three result operations, represented
  output witnesses, source audits, candidate/Apply guards, and malformed
  refusal. Focused matrix: **3 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_qualification_matrix.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_QUALIFICATION_MATRIX_REPORT.md`.
- [x] Add a persisted version-1 generalized Boolean modifier record with
  schema-0 alias migration, canonical roundtrip, deterministic validation, and
  explicit diagnostic-only evaluation status. Focused contract: **5 tests
  passed**. Evidence:
  `crates/ezee-core/src/boolean_modifier.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_PERSISTED_MODIFIER_REPORT.md`.
- [x] Add an exported transaction foundation binding revision, digest, source,
  allocator, history, and selection guards, with staged IDs, clone-then-validate
  atomicity, rollback, deterministic plan identity, and diagnostic simulation.
  Focused transaction unit tests: **7 passed**. Evidence:
  `crates/ezee-core/src/boolean_apply_transaction.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_APPLY_TRANSACTION_FOUNDATION_REPORT.md`.
- [x] Run the next serialized frozen-source validation for these modules. The clean locked workspace run covers the persisted modifier and transaction-foundation suites; evidence: `docs/acceptance/AGGREGATE_WORKSPACE_TEST_20261201.md` and `artifacts/aggregate-workspace-test-20261201.log`.
- [x] Verify the focused integration boundary: formatting, workspace check,
  strict all-target Clippy, modifier **5/5**, qualification matrix **3/3**,
  and transaction foundation **7/7** all pass. Aggregate workspace test
  retries remain host-resource blocked while unrelated stable-toolchain builds
  are active; no publication or mutation gate is changed.
- [ ] Integrate the persisted modifier with scene dependencies and implement
  real transactional scene Apply only after all qualification gates are true.

## Parallel G2/G3/G5 qualification lanes — 2026-11-06

- [x] Add deterministic G2 boundary coverage for f32 extremes, near-coplanar
  slivers, and zero/over-limit accounting refusal. Evidence:
  `crates/ezee-core/tests/boolean_extreme_qualification.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_G2_BOUNDARY_REPORT.md`.
- [x] Add G3 surface fixtures for rotated, concave, nested-cavity,
  disconnected/contained, and invalid-winding Boolean cases. Focused campaign:
  **5 tests passed**. Evidence:
  `crates/ezee-core/tests/boolean_g3_surface_fixtures.rs` and
  `docs/acceptance/GENERAL_BOOLEAN_G3_SURFACE_FIXTURE_REPORT.md`.
- [x] Add a metadata-only shared human/agent command vocabulary for bevel,
  extrude, loop, inset, transform, and Boolean preview, with proposed 3ds Max,
  Blender, and Maya shortcut profiles. Execution and mutation remain false.
  Evidence: `docs/acceptance/INTERACTION_COMMAND_CONTRACT_REPORT.md`.
- [x] Focused lane checks pass: G2 **3/3**, G3 **5/5**, Rust interaction
  contract **2/2**, and Python interaction contract **3/3**; formatting passes.
- [x] Run the serialized frozen-source workspace validation: **841 Rust tests
  passed, zero failed, 15 ignored across 86 suites; 27 Python tests passed;
  formatting, locked workspace check, and strict all-target Clippy passed**.
  Evidence: `artifacts/validation-boolean-g2-g3-g5-20261106.json`.
- [ ] Complete full predicate/contact/output qualification before enabling a
  public generalized Boolean modifier or transactional Apply mutation.

## Predicate intervals, modifier contract parity, and seeded qualification campaign — 2026-11-06

- [x] Add a separately checked outward-rounded predicate-error interval
  witness for result coordinate/operation scale, with deterministic refusal for
  non-finite vertices, invalid triangle indices, invalid scales, and overflow.
  Keep `propagated_error_certified: false`.
- [x] Add versioned read-only `general_boolean` discovery metadata across Rust
  compatibility, synchronous/asynchronous Python, and MCP. It describes
  canonical dependency identity, future modifier/Apply schemas, candidate guard
  fields, unavailable gates, and false mutation effects.
- [x] Add an independent seeded qualification campaign covering nine
  operation/scale cases, preview-cache identity changes, cancellation, weighted
  geometry-budget refusal, and Apply-plan tamper/replay refusal.
- [x] Integrate three parallel lanes and pass frozen-source validation: **831
  Rust tests pass, zero fail, 15 ignored across 84 suites; 27 Python tests
  pass; formatting, locked workspace check, and strict all-target Clippy
  pass**. Evidence:
  `artifacts/validation-boolean-predicate-contract-campaign-retry-20261106.json`.
- [ ] Complete full predicate/contact/output qualification before enabling
  public modifier or transactional Apply mutation.


## Transitive dependency closure, output feature witnesses, and Apply lifecycle — 2026-11-06

- [x] Add deterministic transitive dependency closure for generalized Boolean
  previews, including duplicate-edge normalization, cycle/missing-object
  validation, and cache keys bound to the full canonical closure.
- [x] Add represented f64/f32 output feature witnesses for minimum vertex-face
  and edge-edge separation. Missing feature families remain explicit zero
  witnesses; no publication gate is relaxed.
- [x] Add a read-only `GeneralBooleanMeshApplyPlan` binding source, candidate,
  result, output-audit, and represented-solid digests, allocator ranges,
  geometry counts, budgets, and explicit false qualification gates.
- [x] Integrate three parallel lanes and pass frozen-source validation: **825
  Rust tests pass, zero fail, 15 ignored across 83 suites; 27 Python tests
  pass; formatting, locked workspace check, and strict all-target Clippy
  pass**. Evidence:
  `artifacts/validation-boolean-transitive-apply-output-20261106.json`.
- [ ] Complete full predicate/construction/output qualification before enabling
  a publishable Boolean modifier or transactional scene mutation.


## Contact matrix, result invariants, preview cache, output orientation, and checkpoint budgets — 2026-11-05

- [x] Add deterministic contact classification coverage for disjoint,
  transverse, coplanar-overlap, tangent/shared-vertex, and ambiguous cases,
  including the frozen shared-edge policy and stable rejection diagnostics.
- [x] Add independent interval-aware volume identities and set-membership
  truth tables for disconnected and nested-cavity union, intersection, and
  difference results.
- [x] Add a bounded session-only generalized Boolean preview cache keyed by
  canonical dependency edges, evaluated branches, transforms, operation, frame,
  and result limits; cache state stays outside serialization and digests.
- [x] Add explicit f64/f32 self-intersection scan completion flags and a
  scale-aware outward-rounded binary32 triangle-orientation interval witness;
  unresolved or reversed winding is refused while publication remains disabled.
- [x] Add an opt-in deterministic checkpoint budget for owned cooperative
  work, with stable exhaustion diagnostics and cancellation precedence. This
  is a work-unit bound, not a wall-clock, RSS, or allocator guarantee.
- [x] Integrate three parallel lanes with separate file ownership and pass
  frozen-source validation: **821 Rust tests pass, zero fail, 15 ignored
  across 83 suites; 27 Python tests pass; formatting, locked workspace check,
  and strict all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-contact-invariants-cancellation-v2-20261105.json`.
- [ ] Complete full predicate/contact/output qualification before changing any
  publication flag or enabling public modifier/Apply mutation.

## Classification/output intervals and candidate publication planning — 2026-11-05

- [x] Add an outward-rounded classification uncertainty interval and use its
  conservative upper endpoint for near-surface sample rejection.
- [x] Add outward-rounded f64/f32 triangle-altitude intervals with finite,
  ordered, degenerate, and overflow refusal in the output audit.
- [x] Add a disposable candidate publication plan that rebuilds fresh result
  and output audits, binds source digests, allocator watermark, planned ID
  range, geometry budget, and audit identity, then refuses publication while
  gates are false.
- [x] Pass frozen-source validation: **810 Rust tests pass, zero fail, 15
  ignored across 83 suites; 27 Python tests pass; formatting, locked workspace
  check, and strict all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-qualification-intervals-20261105.json`.
- [ ] Complete full predicate/contact/output qualification before changing any
  publication flag or enabling public modifier/Apply mutation.

## Output-feature intervals, Apply guards, and mutation readiness — 2026-11-05

- [x] Add outward-rounded f64 vertex-separation intervals across represented
  f64 and rounded f32 feature scans, with finite/ordered/overflow refusal and
  explicit audit fields. Keep `output_geometry_qualified: false`.
- [x] Add a read-only transactional Apply guard snapshot covering revision,
  content/state digests, source-mesh digests, and component/modifier/shape-key
  allocator watermarks. Revalidation refuses publication without mutation.
- [x] Extend sync/async/MCP Apply preflight with optional expected digest and
  explicit project/revision/digest/allocator/history mutation guards. Dry-run
  and all mutation effects remain false.
- [x] Pass frozen-source validation: **807 Rust tests pass, zero fail, 15
  ignored across 83 suites; 27 Python tests pass; formatting, locked workspace
  check, and strict all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-feature-apply-20261105.json`.
- [ ] Complete full numerical/contact qualification and only then implement
  publishable modifier and transactional Apply mutation.

## Event intervals, modifier boundary, and Apply preflight — 2026-11-05

- [x] Add outward-rounded serialized construction-error intervals to
  intersection events. Same-key reuse now combines interval upper bounds with
  input roundoff, and invalid, inverted, non-finite, or overflowing intervals
  reject deterministically.
- [x] Add an internal read-only Boolean modifier evaluation boundary that
  reuses scene preview guards and returns explicit numerical/output/dependency/
  transaction gate status. Publication and mutation remain refused.
- [x] Add sync/async/MCP Apply preflight metadata requiring `dry_run: true`,
  checking revision guards, and returning unavailable gate reasons without
  geometry, IDs, history, or scene mutation.
- [x] Pass frozen-source validation: **804 Rust tests pass, zero fail, 15
  ignored across 83 suites; 27 Python tests pass; formatting, locked workspace
  check, and strict all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-workflow-preflight-20261105.json`.
- [ ] Complete full predicate/construction interval propagation, qualify output
  publication, and implement transactional Apply and public mutation only
  after every gate is certified.

## Shell-volume intervals, scene cache invalidation, and capability gates — 2026-11-05

- [x] Propagate shell signed-volume and shell-error witnesses through checked,
  outward-rounded finite-neighbor intervals before the occupied-volume
  ambiguity gate. Reject negative, non-finite, and overflowing shell inputs;
  keep `propagated_error_certified: false`.
- [x] Extend read-only preview invalidation evidence across sampled frame,
  animated transform keyframes, base transforms, evaluated modifier branches,
  and canonical dependency-edge traces.
- [x] Publish explicit future workflow gates and capability states through the
  sync/async/MCP contract metadata. Preview is available/read-only/diagnostic;
  generalized modifier and Apply remain unavailable with reasons.
- [x] Pass frozen-source validation: **801 Rust tests pass, zero fail, 15
  ignored across 83 suites; 25 Python tests pass; formatting, locked workspace
  check, and strict all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-cache-qualification-20261105.json`.
- [ ] Complete full predicate/construction interval propagation, qualified
  Boolean modifier evaluation, transactional Apply, and public mutation
  workflows.

## Propagated intervals, dependency graph, and agent contract metadata — 2026-11-04

- [x] Replace the scalar propagated-error aggregation with outward-rounded,
  finite-neighbor interval arithmetic for ordered stitching and aggregate
  terms. Reject non-finite, inverted, and overflowing intervals while keeping
  `propagated_error_certified: false`.
- [x] Add a canonical scene dependency trace with ordered target/operand edges,
  deterministic missing-object diagnostics, and direct/indirect cycle refusal
  before preview evaluation. Keep the preview read-only and diagnostic-only.
- [x] Add metadata-only `boolean_preview_contract` parity for synchronous and
  asynchronous Python clients plus MCP `ezee_boolean_contract`, documenting
  operations, targets, guards, effects, explicit false qualification flags,
  and current limitations without reading or mutating a scene.
- [x] Integrate three parallel lanes centrally and pass frozen-source
  validation: **799 Rust tests pass, zero fail, 15 ignored across 83 suites;
  25 Python tests pass; formatting, locked workspace check, and strict
  all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-dependency-contract-20261104.json`.
- [ ] Complete full predicate/construction interval propagation, scene cache
  invalidation across all dependency types, a qualified Boolean modifier,
  transactional Apply, and public human/agent mutation workflows.

## Transform-aware preview, propagated-error witness, and async agent parity — 2026-11-04

- [x] Transform the evaluated operand into target-local space for the
  read-only generalized Boolean preview, validate finite nonsingular sampled
  transforms, include transforms in dependency keys, and preserve winding
  policy for a future signed-scale contract.
- [x] Add bounded result-level propagated-error witness fields for
  classification, stitching, and aggregate finite/index checks while keeping
  `propagated_error_certified: false`.
- [x] Add asynchronous Python `boolean_preview` parity and retain the strict
  diagnostic-only MCP contract with revision/digest stability guards.
- [x] Integrate three parallel implementation lanes centrally and pass the
  frozen-source workspace validation: **798 Rust tests pass, zero fail, 15
  ignored across 83 suites; 23 Python tests pass; formatting, locked check,
  and strict all-target Clippy pass**. Evidence:
  `artifacts/validation-boolean-transform-error-20261104.json`.
- [ ] Complete full interval propagation, transform/cycle-aware scene
  dependencies, a qualified Boolean modifier, transactional Apply, and public
  human/agent mutation workflows.

## Numerical witness, scene preview, and agent preflight — 2026-11-04

- [x] Add a finite-neighbor binary32 round-trip interval witness covering zero,
  subnormals, normal values, and maximum finite values. Keep propagated-error
  and publication certification false until construction/classification errors
  are enclosed too.
- [x] Add read-only `Scene::general_boolean_preview` evaluation over two object
  dependency branches at one frame/target, with deterministic branch keys,
  same-object refusal, source immutability, and no scene-ID allocation.
- [x] Add Python `Client.boolean_preview` and MCP `ezee_boolean_preview` with
  strict read-only schemas, revision/digest stability guards, and explicit
  `diagnostic_only`/false qualification flags.
- [x] Pass central validation: 795 Rust tests pass, zero fail, 15 ignored
  across 83 suites; 16 Python Boolean/MCP tests pass; formatting, locked
  workspace check, and strict all-target Clippy pass. Evidence:
  `artifacts/validation-boolean-preview-20261104.json`.
- [ ] Complete full interval propagation, transform-space/cycle-aware scene
  dependencies, a qualified Boolean modifier, transactional Apply, and public
  human/agent mutation workflows.

## Cooperative Boolean cancellation — 2026-11-04

- [x] Thread one shared `AtomicBool` through source extraction, source/solid
  qualification, intersection events, fragment construction, f64 result
  classification/stitching, represented-output audits, disposable f32
  candidates, mesh/UV validation, and half-edge construction.
- [x] Add deterministic private checkpoint tests for nested geometry loops,
  streaming digests, shell nesting, result/output publication, candidate ID
  allocation, rounded-solid validation, UVs, normals, fans, and twin links.
- [x] Add public pre-cancel, false-token byte-identity, source immutability,
  allocator-watermark, and retry coverage for all 10 token-aware entries.
- [x] Pass central frozen-source validation: 791 Rust tests pass, zero fail,
  15 ignored across 83 suites; formatting, locked workspace check, and strict
  all-target Clippy pass. Evidence: `artifacts/validation-boolean-cancellation-20261104.json`.
- [ ] Qualify hard responsiveness, peak-resource behavior, rigorous propagated
  error intervals, complete numerical/contact scope, and public scene/agent
  Boolean workflows. Cancellation remains cooperative at observed checkpoints.

## Represented Boolean output and disposable meshes — 2026-11-04

- [x] Add source-bound output auditing that rebuilds the entire f64 result and
  binds coordinates, operation decisions, UV/materials, and source provenance.
- [x] Audit both represented f64 and rounded f32 surfaces: finite round trips,
  triangle altitude/orientation, edge/fan topology, prescribed shared contacts,
  nonadjacent intersections, and vertex/face/edge feature separation.
- [x] Add exact symbolic shared-contact plane proofs, preserving rejection of
  folded adjacency, intersecting shells, and positive-area overlap.
- [x] Create actual disposable f32 Mesh candidates with target-local all-new IDs,
  checked allocator preflight, UV/material lineage, cleared corner normals,
  fresh Mesh validation, and fresh rounded-solid qualification.
- [x] Pass 11 independent output oracle tests and 5 candidate lifecycle/replay
  tests, including actual union/intersection/difference meshes, cavities,
  disconnected results, precision collisions, tampering, and exact ID/byte caps.
- [x] Pass 5 adversarial output regressions and final frozen-source integration:
  761 Rust tests pass, zero fail, and 15 remain ignored across 81 suites.
  Formatting, workspace compilation, and strict workspace Clippy pass.
- [ ] Complete rigorous propagated construction/classification/output intervals,
  the full declared numerical/contact matrix, and responsive upstream
  cancellation before closing G3 or exposing public general Boolean surfaces.
- [ ] Integrate the qualified evaluator into scene dependencies, the Boolean
  modifier, preview/Apply transactions, and shared human/agent commands.

The candidate contains a real editable f32 Mesh but remains disposable and
unqualified for scene publication. `binary32_candidate_checked` describes the
bounded conversion; `output_geometry_qualified` and `propagated_error_certified`
remain false. [Decision 0047](docs/decisions/0047-general-boolean-represented-output-audit.md)
records this boundary. See the
[kernel report](docs/acceptance/GENERAL_BOOLEAN_OUTPUT_KERNEL_REPORT.md),
[oracles](docs/acceptance/GENERAL_BOOLEAN_OUTPUT_ORACLE_REPORT.md), and
[review](docs/acceptance/GENERAL_BOOLEAN_OUTPUT_REVIEW.md).
Integration authority: `artifacts/validation-g3-output-20261104.json`.

## Disposable Boolean result prototype — 2026-11-04

- [x] Rebuild fresh source-solid qualification and G2 fragments before result
  classification; bind source/fragment identities and preserve both sources.
- [x] Add bounded union, intersection, and ordered-difference truth tables,
  operand-scoped source corners, shared event vertices, reversed tool-cut UVs,
  material provenance, and deterministic disposable f64 triangles.
- [x] Check opposite edge incidence, connected vertex fans, shell nesting,
  cavity orientation, and occupied volume with determinant cancellation
  measurement bounds. Precheck shell-pair limits before quadratic allocation.
- [x] Pass five focused API tests, two private sample regressions, eleven
  independent oracle tests, and five adversarial tests. Cover transverse,
  internal-loop, nested, disconnected, cavity, empty-result, budget, and
  storage-reordering cases.
- [x] Extend G2 evidence with fresh-process byte replay, dyadic/oblique coverage,
  finite extreme-scale checks, and all 720 node/constraint insertion orders.
- [x] Validate frozen source: 736 Rust tests pass, zero fail, and 15 remain
  ignored across 78 suites. Formatting, workspace compilation, and strict
  workspace Clippy pass with source identity checked after every stage.
- [ ] Complete result numerical/output qualification, binary32 feature and
  self-intersection checks, Mesh-ID lifecycle, and responsive cancellation.
- [ ] Integrate scene dependencies, a Boolean modifier, and shared native,
  Python, CLI, and MCP commands after the pure result boundary is qualified.

This is a Rust diagnostic graph with `output_geometry_qualified: false`.
`complete` means the bounded f64 prototype finished its checks; it does not
authorize a publishable mesh or close G3. Empty results remain explicit failures.
The three lanes keep production, independent oracles, and review in separate
files; shared exports, evidence, and packaging remain centrally integrated.

Evidence: [kernel report](docs/acceptance/GENERAL_BOOLEAN_RESULT_KERNEL_REPORT.md),
[independent oracles](docs/acceptance/GENERAL_BOOLEAN_RESULT_ORACLE_REPORT.md),
and [review](docs/acceptance/GENERAL_BOOLEAN_RESULT_REVIEW.md).
Integration authority: `artifacts/validation-g3-result-20261104.json`.

## Constrained Boolean fragment slice — 2026-11-04

- [x] Pin Spade 2.15.0 behind a normalized barycentric CDT wrapper, retain
  dependency notices, and record numerical, domain, determinism, and resource
  boundaries in [decision 0046](docs/decisions/0046-general-boolean-constrained-triangulation.md).
- [x] Add immutable `general_boolean_fragment_ledger` diagnostics with typed
  source-corner/event identity, shared edge/fan segmentation, actual triangle
  fragments, per-source UV/material lineage, and complete local coverage checks.
- [x] Preserve closed-loop interiors and reject unresolved crossings, overlaps,
  T junctions, slivers, near-distinct vertices, and budget overruns atomically.
  Source-edge local coordinates require symbolic support, and the combined
  event/frame/arithmetic error must fit `tau/8`.
- [x] Pass six focused API tests, four independent production oracles, seven
  integer oracle controls, five adversarial tests, and two private regressions.
  Evidence includes an area-4 interior plus area-124 exterior, multiple/nested
  loops, exact caps, non-dyadic edges, attributes, reorderings, and sparse IDs.
- [x] Add two independent persisted-quad fan-diagonal event regressions with
  piecewise-affine UV reconstruction and storage-reordering byte determinism.
- [x] Pass full workspace integration: 710 Rust tests / zero failures /
  15 ignored across 73 suites; formatting, workspace compilation checks, and
  strict workspace Clippy pass. The failed disk-full build is retained
  separately from the successful clean retry.
- [x] Build the release and verify generated APIs plus release-backed Python:
  286 cases / 284 passed / 2 opt-in skips. A verified current-source regression
  smoke passes 512 scheduled cases / 2,048 evaluations with zero findings.
  This smoke does not exercise fragment construction or qualify sustained CSG
  fuzzing; fragment evidence comes from the focused suites above.
- [ ] Complete full G0/G1/G2 numerical/constraint qualification, broader private
  permutations and process replay, responsive cancellation, and measured
  resource envelopes. Weighted geometry accounting is not a process RSS cap.
- [ ] Require fresh source-solid qualification, classify and stitch fragments,
  qualify publishable f32 output and closed result topology, then implement
  scene dependencies, a Boolean modifier, and shared human/agent surfaces.

The [fragment report](docs/acceptance/GENERAL_BOOLEAN_FRAGMENT_KERNEL_REPORT.md),
[independent oracle report](docs/acceptance/GENERAL_BOOLEAN_FRAGMENT_ORACLE_REPORT.md),
and [review](docs/acceptance/GENERAL_BOOLEAN_FRAGMENT_REVIEW.md) define the
bounded evidence. Fragment `complete` denotes local source-triangle coverage;
the separate self-intersection and solid-qualification APIs are not implicitly
run. No general Boolean result, public command, or modifier is enabled.

Integration authority: `artifacts/validation-g2-fragments-20261104.json`.
Development archive: `artifacts/ezee-3d-0.1.0-dev-g2-fragments-20261104.zip`;
its adjacent checksum and
`artifacts/verify-g2-fragments-20261104/verification.json` identify the package.

## General Boolean qualification slice — 2026-11-04

- [x] Accelerate the diagnostic cross-source broad phase with a deterministic
  inclusive X-axis sweep. Candidate content remains equal to an independent
  Cartesian oracle; actual full AABB tests and retained candidates have exact,
  atomic caps. The 1,536-triangle fixture stays below 20,000 full tests versus
  more than 2.3 million Cartesian combinations.
- [x] Add bounded source-shell qualification: oriented edge-connected shells,
  signed-volume error bounds, exact-predicate containment retries, parent/depth
  chains, alternating outer/cavity/island winding, and explicit resource/error
  boundaries. The focused shell suite passes 11/11.
- [x] Add a guarded transverse intersection-event ledger with source support
  keys, deterministic event reuse, endpoint construction bounds, canonical
  barycentrics/UV provenance, and explicit tangent/coplanar/ambiguous rejection.
  The focused event suite passes 6/6 and an independent oblique analytic suite
  passes 2/2.
- [x] Extend prescribed-contact qualification with exact collinear source-line
  interval proofs. Concave L and genus-one through-hole source fixtures pass
  four independent tests; same-directed overlapping edges remain rejected.
- [x] Integrate the three lanes: 684 Rust tests pass / zero failures / 15
  ignored; strict workspace Clippy, formatting, release compilation, generated
  API checks, and the release-backed Python suite pass (286 cases / 284 passed /
  2 opt-in skips). Four-family current-source smoke passes 512 scheduled cases /
  2,048 evaluations, with all eight reports/logs verified and zero findings.
- [ ] Complete the remaining G0/G1 evidence: constrained triangulation choice,
  full fan-diagonal and extreme/near-parallel numerical coverage, binary32
  output/error propagation, complete source qualification, and replayable
  result topology. No general Boolean mesh, modifier, or public command is
  enabled by this slice.

Evidence and boundaries: [event ledger report](docs/acceptance/GENERAL_BOOLEAN_EVENT_LEDGER_REPORT.md),
[solid qualification report](docs/acceptance/GENERAL_BOOLEAN_SOLID_QUALIFICATION_REPORT.md),
[implementation plan](docs/acceptance/GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md),
and [decision 0045](docs/decisions/0045-general-boolean-construction-and-event-identity.md).
Integrated evidence: `artifacts/validation-g1-qualification-20261104.json`.
The development archive is
`artifacts/ezee-3d-0.1.0-dev-g1-qualification-20261104.zip`; its adjacent checksum
and external extraction record identify the build. Earlier source-audit
campaigns/packages below retain their historical candidate identity. The new
smoke is bounded diagnostic regression evidence, with no sustained/general-CSG
qualification claim.

## Three-agent source audit and observation binding — 2026-11-04

- [x] Add opt-in `general_boolean_source_audit` with deterministic source-record
  digests, separate pair/candidate/finding limits, and report/reject policies.
  Shared vertices/edges require geometric contact checks; adjacent overlap and
  intersecting closed shells produce findings. Finding overflow is an error.
- [x] Add independent folded-adjacency and exact finding-cap regressions;
  extend seeded original/rotated cube witnesses with source audits and storage
  reordering. The focused source suite passes 11 tests.
- [x] Add read-only `--prepare-observation` and require exact finalized-session,
  report-byte, app, recorder, and checkpoint-head bindings during session
  annotation. All seven generated workflow rows remain unobserved. The focused
  helper suite passes 61 mocked tests.
- [x] Integrate separate file ownership and an independent source-audit review.
  Full Rust validation passes 651 tests / 0 failed / 15 ignored, strict workspace
  Clippy and formatting pass; runner/verifier guards pass 36 tests.
- [x] Run all four seeded families for at least 60 measured seconds each:
  377 batches / 96,512 scheduled cases / 386,048 evaluations, zero findings.
  Read-only verification checks all 754 reports and 754 logs against stable
  current source/executable identity. This is bounded regression evidence.
- [x] Build release binaries and verify generated APIs plus the release-backed
  Python suite: 286 cases / 284 passed / 2 opt-in skips. Registry/schema stay
  94 commands / 51 native actions / 145 entries / schema 21.
- [ ] Complete shell containment/orientation and numerical qualification,
  shared intersection endpoints, fragment splitting, classification, stitching,
  and the scene-aware Boolean modifier. Combined stages G0/G1 remain open.
- [ ] Complete sustained fuzz/sanitizer/lower-resource qualification and real
  native/reader/expert/performance/support/public-alpha acceptance.

Scope: [source audit](docs/acceptance/G0_G1_IMPLEMENTATION_NOTE.md),
[native observation binding](docs/acceptance/NATIVE_SEMANTIC_NEXT_NOTE.md),
and [bounded campaign](docs/acceptance/ROBUSTNESS_NEXT_RUN_NOTE.md).
The ordinary ledger's `self_intersections_checked` remains false; the optional
surface audit does not qualify shell semantics or produce general CSG results.
Evidence: `artifacts/validation-source-audit-20261104.json` and
`artifacts/robustness-all-families-one-minute-verification-20261104.json`.
The development package is
`artifacts/ezee-3d-0.1.0-dev-source-audit-20261104.zip`; use its adjacent checksum
and `artifacts/verify-source-audit-20261104/verification.json` for its identity.

## General Boolean groundwork and resumable native sessions — 2026-11-04

- [x] Add the Rust-only `general_boolean_ledger`: deterministic attributed
  source triangles, local closed-mesh checks, stable bounded AABB candidates,
  and explicit disjoint/transverse/coplanar/tangent/ambiguous pair diagnostics.
  Inputs and ID allocators remain untouched; this returns no Boolean mesh.
- [x] Select and pin adaptive source predicates, retain the dependency notice,
  and verify cancellation/scale cases against an independent integer oracle.
  See [decision 0044](docs/decisions/0044-general-boolean-predicate-boundary.md).
- [x] Bound malformed face, vertex, attribute-map, triangle, pair, and event
  work. Eight core regressions cover sparse/reordered IDs, attributes, rotated
  intersections, contact/ambiguity, invalid sources, and budget failures.
- [x] Add immutable/deterministic general-ledger witnesses for original and
  rotated sources to the seeded Boolean-pair campaign.
- [x] Implement native session create/append/finalize with pinned window/process
  creation/binary/helper identity, global event numbering, unique chunk IDs,
  optimistic head guards, writer locks, atomic snapshots, and hash-linked
  checkpoint records. The 52 focused tests use mocked input; real workflows
  remain unqualified.
- [x] Add read-only campaign evidence verification with explicit historical
  scope, checksum anchors, replay/hash/count/time/resource checks, and rejection
  of unsupported release claims. Prior campaign artifacts remain immutable.
- [ ] Complete G0 numerical/construction/triangulation decisions and G1 global
  source self-intersection qualification/shared constructed-event identity.
- [ ] Implement fragment splitting, solid classification, stitching, and the
  scene-aware non-destructive Boolean modifier (G2–G6).
- [ ] Complete all-family long-run/sanitizer/lower-resource qualification and
  real native/reader/performance/support/public-alpha acceptance.

The [ledger report](docs/acceptance/GENERAL_BOOLEAN_LEDGER_REPORT.md),
[general Boolean checklist](docs/acceptance/GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md),
[native session instructions](docs/NATIVE_OS_INPUT.md#resumable-input-sessions--2026-11-04),
and [campaign report](docs/acceptance/SEEDED_ROBUSTNESS_CAMPAIGN_REPORT.md)
define the implemented boundaries. Whole G0/G1 stages and generalized CSG
remain open; `self_intersections_checked` stays false.

Integrated verification passes **648 Rust tests / 0 failed / 15 ignored**,
strict workspace Clippy, formatting, release compilation, and generated API
checks. The current-candidate four-family smoke passes **512 scheduled cases /
2,048 evaluations**, with zero findings and stable source/executable identity;
the read-only verifier checks every report/log and process replay. Runner and
verifier guards pass **36 tests**. Authority:
`artifacts/robustness-ledger-session-smoke-20261104/campaign.json` and
`artifacts/robustness-ledger-session-smoke-verification-20261104.json`.
This is a short seeded capture; all-family sustained qualification remains open.

Python discovery passes **277 cases / 275 passed / 2 opt-in skips** against the
fresh release CLI, including the 52 mocked native-recorder tests. The registry
remains **94 scene commands / 51 native actions / 145 entries**, schema 21.
Integrated evidence: `artifacts/validation-general-ledger-session-20261104.json`.
The refreshed development archive is
`artifacts/ezee-3d-0.1.0-dev-ledger-sessions-20261104.zip`; its external checksum
and fresh-extraction verification identify the delivered candidate.
Fresh extraction passes binary hashes, registry/schema, packaged Python box
example, sample assets, launcher, updated session-helper/notice identity, and
synthetic native operation-panel smoke. Verification authority:
`artifacts/verify ledger sessions corrected 20261104/verification.json`.

## Intersecting box Booleans and acceptance tooling — 2026-11-04

- [x] Implement union, intersection, and ordered difference for verified
  eight-corner, six-quad axis-aligned box solids. The bounded cell arrangement
  stitches closed surfaces, handles cavities/disconnected results, preserves
  source-face/material/UV provenance, clears stale corner normals, and uses
  deterministic checked IDs. Seven geometry tests include a 125-offset sweep;
  the previously ignored overlapping-cube oracle now passes against production.
- [x] Expose `mesh.boolean_boxes` as a version-1 scene command with dry-run,
  atomic rollback, named-selection pruning, history, save/reopen, and journal
  replay. Four focused transaction/registry tests pass.
- [x] Add native Box union/intersection/difference choices using the existing
  disposable preview and Apply/Reset/Cancel flow. Five focused native Boolean
  tests pass, including all three new operations.
- [x] Regenerate Python commands and public references. CLI, Python sync/async,
  and MCP parity pass for all three operations; discovery now reports
  **94 scene commands / 51 native actions / 145 total entries**.
- [x] Add a rendered comparison and editable source-box project through
  `examples/boolean_boxes_model.py`. See `docs/MODELING_BOOLEAN_BOXES.md`.
- [x] Harden native semantic recorder promotion: ordered disjoint event
  ownership, full requested-event traces, foreground/process-owner evidence,
  complete observer snapshots, and input SHA-256 binding. Focused tests pass
  **32/32**. A fresh Windows observation retry still times out on capture and
  exposes only window chrome; no semantic acceptance is claimed.
- [x] Add a reproducible four-family robustness runner with process replay,
  source/executable identity, bounded time, observed memory, and persisted
  findings. The first smoke passes 512 scheduled cases / 2,048 evaluations.
- [x] Verify the integrated source: **637 Rust tests passed / 0 failed /
  15 ignored**; Python **257 cases / 255 passed / 2 skipped**; strict Clippy,
  formatting, and generated API checks pass.
- [ ] Finish arbitrary-mesh intersection/splitting/stitching and a robust
  Boolean modifier. Box geometry is one implemented fixture family, not the
  whole CSG milestone.
- [ ] Complete all-family sustained fuzzing, sanitizer/lower-resource evidence,
  real Windows workflows, reader/expert review, presentation FPS, qualified
  responsiveness, support policy, and public-alpha publication.

The geometry and seeded-run contracts are recorded in
`docs/acceptance/BOOLEAN_BOX_KERNEL_REPORT.md` and
`docs/acceptance/SEEDED_ROBUSTNESS_CAMPAIGN_REPORT.md`. Earlier records below
describe their dated candidates; newer evidence supersedes their source status
without changing historical package identities.

The testable development package is
`artifacts/ezee-3d-0.1.0-dev-box-booleans-20261104-r2.zip` (about 30 MB).
Fresh extraction verifies both binary hashes, schema 21, registry, packaged
Python comparison, sample assets, launchers, and native operation-panel smoke.
Authority: `artifacts/verify box booleans r2 20261104/verification.json`.
Integrated evidence: `artifacts/validation-box-booleans-20261104.json`.
This package does not close public-alpha acceptance.

The integrated four-family smoke after the Windows checkpoint retry fix passes
512 scheduled cases / 2,048 evaluations; runner guards pass 12 tests. The
ten-minute Boolean-pair run completed successfully in **602.234 seconds** with
**74 batches / 18,944 scheduled cases / 75,776 evaluations**, zero findings,
verified process replays, and stable source/executable identities. Authority:
`artifacts/robustness-boxes-ten-minute-fixed-20261104/campaign.json`.
All-family ten-minute runs, four-hour qualification, coverage-guided fuzzing,
sanitizers, and sustained-fuzzing acceptance remain open.

### Three-agent follow-up

- [x] Run three parallel agents with separate file ownership: general Boolean
  design, robustness qualification, and native acceptance preparation. The main
  agent owns shared roadmap/status integration and final verification.
- [x] Write the staged [general Boolean implementation checklist](docs/acceptance/GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md),
  including source qualification, robust predicates, fragment splitting,
  stitching, scene dependencies, modifier lifecycle, and human/agent parity.
  This is a design deliverable; implementation stages G0–G7 remain open.
- [x] Audit retained native evidence and prepare a [capture-first acceptance run](docs/acceptance/NATIVE_ACCEPTANCE_NEXT_RUN_PLAN.md)
  with an empty manifest. The current helper cannot merge separate dispatch
  reports into one verified session; that tooling prerequisite remains open.
- [ ] Execute the remaining ten-minute robustness families, then the longer
  qualification matrix.
- [ ] Freeze the generalized Boolean numerical/dependency decision (G0), then
  implement source qualification and the shared intersection ledger (G1).
- [ ] Resolve native session recording and obtain visible current-candidate
  observations before claiming native or reader acceptance.

## Historical groundwork — Boolean preflight and malformed-input coverage — 2026-11-01

The next implementation pass has started with two executable foundations:

- [x] Add a conservative Boolean operand preflight in the shared Rust core.
  It validates finite, renderable, closed, outward-oriented solids and returns
  deterministic bounds, volume, tolerance, and operand-relation metadata.
  Disjoint operands are accepted for a future kernel; touching, overlapping,
  nested, coplanar, and tangent bounds are rejected atomically until surface
  intersection and stitching exist. Focused coverage is in
  `crates/ezee-core/tests/boolean_preflight.rs` (4 passed).
- [x] Add fixed-seed malformed-input regression coverage for mesh JSON,
  sparse and near-`u64::MAX` IDs, allocator edges, non-finite values, malformed
  command envelopes, and atomic command rollback. The suite uses panic guards
  and a 512 KiB case bound; `crates/ezee-core/tests/malformed_input_fuzz.rs`
  passes 5 tests.
- [x] Re-run the full workspace test suite and strict Clippy after integration.

- [x] Implement the first executable Boolean geometry slice for separated
  closed solids. `boolean_union_disjoint` preserves both disconnected surfaces,
  remaps right-hand IDs with checked allocation, retains UV/corner-normal/
  material lineage, and validates the resulting mesh. Focused union coverage
  passes 3 tests; independent union-oracle coverage passes 4 tests with 1
  explicitly ignored future scene-command/API parity contract.

- [x] Add the native Boolean operation panel. It exposes explicit target and
  operand selectors, disposable preview feedback, Apply/Reset/Cancel behavior,
  and one-step undo/redo. Focused native coverage passes 2 tests and the full
  app suite passes 200 tests with 10 GPU tests ignored.
- [x] Add Boolean accessibility and keyboard traversal coverage. Target and
  operand selectors, missing/equal-operand feedback, preview status, and
  Apply/Reset/Cancel are named through AccessKit; Tab traversal reaches both
  selectors and all footer actions. See
  `docs/acceptance/BOOLEAN_UI_ACCESSIBILITY.md`.
- [x] Add cross-surface Boolean parity coverage for Python sync/async clients,
  CLI, and MCP. The new suite covers dry-run atomicity, commit, undo/redo,
  save/reopen, stale revisions, malformed input, and deterministic `ui_busy`
  propagation. The focused parity run passes 5 tests; the combined targeted
  API run passes 11 tests.
- [x] Add bounded deterministic Boolean robustness coverage. The new
  `boolean_robustness.rs` harness sweeps 64 fixed seeds, malformed mesh and
  command-wire mutations, semantic zero IDs, panic guards, deterministic
  serialization, failed-scene atomicity, and a normalized core/JSON-RPC result
  comparison. It passes 5 tests. This remains
  pre-fuzz evidence rather than a sustained fuzz or sanitizer qualification.

- [x] Capture fresh current-candidate performance and support-boundary evidence
  for the headless CLI and scripted native probes. The reports bind the
  Windows 10/Vulkan/RTX 3090 Ti reference configuration, preserve normalized
  contracts and hashes, and keep presentation FPS, interactive startup,
  minimum-support, and public-alpha gates open.
- [x] Run the guarded native OS-input probe against the current workspace build
  and preserve its delivery/observation boundary. One isolated `Esc` packet
  was dispatched successfully; capture exposed only window chrome and semantic
  acceptance remains open. See `docs/NATIVE_OS_INPUT.md`.
- [x] Add a schema-2 semantic-observation manifest and guarded recorder
  annotation path. Seven workflow steps now require an observer, result, and
  assertions before promotion; deterministic helper coverage passes 23 tests.
  The manifest remains open until an external observer supplies real semantic
  evidence.
- [x] Add Boolean human/agent conflict parity. Headless command-log parity
  passes 2 tests with one native test skipped; the opt-in release bridge run
  passes 2/2 and verifies real `ui_busy`, dry-run preservation, and MCP parity
  during a human draft.
- [x] Freeze the first overlapping-cube intersection/difference contract in
  `docs/acceptance/NEXT_BOOLEAN_INTERSECTION_PLAN.md`. The active test verifies
  analytic bounds, volumes, counts, and the stable disjoint-only rejection;
  the ignored hand-off oracle passes explicitly when requested. Surface
  splitting/stitching remains unimplemented.

The fresh local release build exposes registry counts of 93 scene commands, 51
native actions, and 144 total entries. Its CLI SHA-256 is
`5086e477133c3a2de3a02724ae701ed182630c319c7a50c918b8e84a066ee6f7`; the
current app SHA-256 after accessibility integration is
`2d9c46faa87cf6146f031f56b519466d2071699ba63f8155c875ee97c5d08863`.
This is development build evidence; the prior acceptance archive remains the
packaged candidate until native acceptance is rerun.

This is a disjoint-union slice, not a completed intersecting CSG operation.
The transactional scene command, generated CLI/Python/MCP registry surface,
native operation-panel slice, and bounded robustness evidence are now covered;
triangle intersection/stitching, long-running fuzzing, real OS-input parity,
and all native/public-alpha acceptance gates remain open.

## V15 state-hash reuse and acceptance preparation — 2026-11-01

V15 is the follow-on acceptance-preparation pass for the verified V14
candidate; it does not represent a new public-alpha release. The Windows-input
helper now handles balanced modifier chords and releases accepted modifiers
after partial dispatch failure. Its focused synthetic regression suite records
17 passing tests. This is packet-construction evidence only: the native editor
has not yet produced a semantic workflow observation.

The source integration adds exact typed state-hash reuse and validation
provenance for imported scenes. Workspace validation passes **594 tests / 0
failed / 13 ignored**, strict formatting and Clippy pass, and exact-release
Python validation passes **232 tests / 231 passed / 1 opt-in native skip**.
On the fixed 103,041-vertex dense fixture, the instrumented release committed-
transform median is **142.9664 ms → 120.9598 ms** (15.39% descriptive reduction);
the ordinary release median is **125.7964 ms**. All recorded preservation
checks pass. The 100 ms target remains open. See
[decision 0043](docs/decisions/0043-state-hash-cache-and-validation-provenance.md).

The final V15 app's scripted native probe also passes for default-cube and empty
startup. Warm update medians are **31.9722 ms / 32.6451 ms**; object Apply is
**827.0060 ms / 832.3906 ms**; Save is **1,295.9561 ms / 1,073.5393 ms**.
These timings exclude OS input, compositor presentation, and FPS. The exact
agent workflow records dry-run, stale-revision, render cancellation, journal
replay, and digest recovery; the native human-draft `ui_busy` sequence remains
open. See [V15 native performance](docs/acceptance/V15_NATIVE_PERFORMANCE_REPORT.md)
and [V15 agent parity](docs/acceptance/V15_AGENT_PARITY_PREP.md).

The hash-bound keyboard retry plan is
`artifacts/native-keyboard-run-manifest-v15-20261101.json`. The latest native
attempt timed out before editor capture/activation, exposed only window chrome,
and sent no keyboard or pointer packet. Keep native OS input, keyboard-only
workflow, NVDA/Narrator, expert-review, presentation-FPS, qualified
responsiveness, support, and publication gates open.

The V15 status record is [here](docs/acceptance/V15_STATUS.md). The frozen
candidate matrix and support rows are in
[V14 next-run plan](docs/acceptance/V14_NEXT_RUN_PLAN.md) and
[V14 next-run manifest](docs/acceptance/V14_NEXT_RUN_MANIFEST.json). Those native
retry records bind V14; native acceptance must be rerun for a later binary.
The final V15 acceptance package is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v15-acceptance-final-verified-20261101.zip`.
Its fresh-extraction result is recorded externally at
`artifacts/verify alpha responsive-v15-acceptance-final-verified 20261101/verification.json`;
the archive's adjacent `.sha256` file is the checksum authority.

## Historical V14 responsive-edit and native-acceptance preparation — 2026-10-31

V14 adds a scoped partial validator for the disposable Scene component-transform
candidate. It checks changed vertices and affected face geometry while retaining
full validation on the public Object API; the Scene path starts from a validated
candidate and does not mutate topology, IDs, UVs, or corner attributes. The
release dense fixture records **349.2560 ms → 145.1838 ms** (**58.4305%
descriptive reduction**) for the committed transform, with topology, selection,
digest, undo, and save/reopen parity preserved. The 100 ms gate remains open.

Native modifier-stack semantics now include modifier names in repeated controls,
contextual action labels, named Mirror axis choices, and visible keyboard focus.
The focused regression passes. The new [V14 native, human, and agent acceptance
checklist](docs/acceptance/V14_NATIVE_HUMAN_AGENT_CHECKLIST.md) defines the
remaining real Windows input, NVDA/Narrator, expert-review, and agent/human
parity evidence. No public-alpha gate is closed by synthetic tests.

The historical V14 source package is `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v14-verified-20261031.zip`; fresh extraction authority is `artifacts/verify alpha responsive-v14-verified 20261031/verification.json`. The package matches the V14 release binaries, schema 21, registry, Python workflow, sample assets, launchers, and human-guide documentation. The public-alpha gates remain open.


> A focused, familiar, scriptable 3D modeler for humans and agents.

This document is the working product, engineering, and validation checklist for EZEE 3D. It is deliberately written as a checklist: every item should become an issue, a commit, a test, or an explicit decision. Check an item only when there is an implementation, a repeatable test, and a short note describing the result.

The product should feel comfortable to a 3ds Max, Maya, or Blender user within minutes, while remaining small enough to understand, automate, and extend. The three applications are inspiration for interaction patterns, not a promise to reproduce every feature.

Status audited 2026-11-01: V15 is the current source integration; V14 remains
the historical candidate bound to the pending native acceptance plans. The development
build supports the modeling-to-render workflow and agent access, but the public-alpha gates in Milestones 6 and 7 remain
open. Read [current progress](docs/PROGRESS.md) and the
[roadmap evidence audit](docs/ROADMAP_AUDIT.md) for the delivered boundary and next
gates. Checkbox counts are bookkeeping, not a product-completion percentage:
this document also contains principles, non-goals, future work, and repeated
milestone requirements. A combined checkbox stays open when any part is missing.

The current alpha-hardening pass adds [candidate support policy](docs/SUPPORT_POLICY.md),
[repeatable performance measurements](docs/PERFORMANCE.md), and keyboard/accessibility
work. The first dense headless run reached 101,400 vertices and 196,608 triangles,
but measured edit and viewport latency keeps the performance gate open.
The support document records tested configurations; minimum OS/GPU requirements
and supported public publication are still pending.

The immediate [next-milestone checklist](docs/ALPHA_READINESS.md#next-milestone-responsive-edits-and-native-acceptance)
covers measuring transaction costs, reducing dense-edit latency with history
and replay parity, native performance measurement, broader keyboard semantics,
real Windows input, screen-reader/expert acceptance, and the final support and
package decision. It is part of the existing release gates; it does not replace
the original first-release promise or the remaining feature work below.

The current V15 status is recorded separately so that synthetic helper tests,
package verification, and host inventory cannot be mistaken for native or
reader acceptance. See [V15 status](docs/acceptance/V15_STATUS.md).

## Historical V13 source integration — 2026-10-31

V13 is a preserved earlier source integration. Mesh validation uses pass-local
position/directed-edge maps, component/corner sets, a max-ID observation,
compact incident counts, and one shared visited array. No persistent cache is
added. Source-order diagnostics, lowest-invalid-vertex errors, and directed-
edge messages remain stable. Two new cases in the eight-test `validation_index`
suite cover near-`u64::MAX` IDs and sparse/reversed fan diagnostics. See
[decision 0042](docs/decisions/0042-pass-local-validation-indexes.md).

The loopback bridge owns each client event subscription and writer thread with
RAII cleanup on malformed UTF-8, disconnect, and write failure. Two real
loopback regressions cover two-client draft/dialog guards, dry runs, stale
revisions, rediscovery, commit, undo/redo, and journal replay. Native semantics
now name outliner visibility, shape controls, and material-dropdown focus
outlines. Focused shape `ArrowUp` retains focus after normal warmup.

Final validation passes **586 Rust tests / 0 failed / 13 ignored**, including
**195 native-app tests / 10 ignored**; exact-release Python records **228 cases:
227 passed / 1 opt-in native skipped**. The release CLI/app hashes are
`71dcf5103e595ced3a2e58ed8e6b3d4ec97093de0f20e4622754c6477240da20` /
`96b2d0913938cb5594826b18c4b12c484c301b0ff8bd643808543e7c276872f6`.
Strict Clippy and formatting pass.

The release-bound dense comparison preserves topology, selection, digest,
undo, and save/reopen checks at **343.1921 ms → 338.5902 ms** (1.3409%
descriptive reduction) and undo **534.8 ms → 531.2498 ms**. Isolated validation
varies **214.9738 ms → 218.6811 ms**, so no isolated speedup is claimed. V12-to-V13
headless contracts are equal; source/viewport/snapshot medians are **99.7441 /
235.9000 / 121.8975 ms**, roughly 43–49% descriptive reductions versus V12.
Exact-app scripted empty/default startup is **705.7920 / 851.0122 ms**; default
cold/warm/orbit/preview/Apply/Save/render are **1023.9111 / 36.0632 / 34.0861 /
246.7829 / 807.3992 / 1102.8627 / 28.4010 ms**. All five native preservation
checks pass, but these timings do not establish OS-input, presentation-FPS,
reader, interactive-startup, cache, or responsiveness acceptance.

The intended package is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Consolidated validation is
`artifacts/validation-v13-20261031.json`. V12 and older evidence remain
historical and immutable. Native input, reader/expert, FPS, qualified
performance, support/publication, Boolean, and sustained-fuzzing gates remain
open.

Final V13 package verification passed for `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Fresh extraction authority is
`artifacts/verify alpha responsive-v13-verified 20261031/verification.json`. The earlier v13-final archive is preserved as an intermediate historical package.
The verification matched the packaged CLI/app binary hashes, schema 21, registry
(92 commands, 51 native actions, 143 entries), packaged Python workflow, sample
assets, launchers, and human-guide documentation. Public-alpha acceptance is
still false: native OS input, NVDA/Narrator and expert review, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit target, save
responsiveness, support/publication policy, Boolean coverage, and sustained
fuzzing remain open.

## Historical V12 source integration — 2026-10-31

The v12 source integration adds candidate-owned component-transform rollback
and conditional shape-target indexing while retaining the atomic public Object
API. Its ordinary-release comparison measures **401.5758 ms → 343.2042 ms** on
one 103,041-vertex mesh; the descriptive **14.54%** reduction leaves the **100
ms target open**. It includes dialog focus/shortcut fixes, stricter performance
evidence, and seeded topology/rollback tests. The earlier three-track baseline
was 572 Rust / 227 default-debug Python passed; final validation passes **581
Rust tests / 13 ignored**, including **192 native-app / 10 ignored**, and
exact-release Python **228 cases: 227 passed / 1 opt-in native skipped**.
Formatting, strict Clippy, generated references, and release compilation pass.

[Progress](docs/PROGRESS.md#v12-source-integration--2026-10-31) indexes exact
binary identities, current-harness headless contract parity, native-v2 reports,
and external package authority; [decision 0041](docs/decisions/0041-candidate-component-transform-ownership.md)
defines ownership. Scripted empty/default startup is **795.7039 ms / 803.7071
ms** with all five preservation checks passing. Direct **8 primitive / 38
operation** panel cases cover popup-first Escape, focus ownership, and live
feedback, while generic current-pass opener validation remains open. Native
input, reader/expert, presentation FPS, qualified performance/startup, support,
and publication gates remain open. V12 extraction success is not preclaimed;
V11b and earlier packages retain immutable historical evidence.

## V10 source integration — 2026-10-31

The narrow transform path transfers its disposable canonical digest cache
after validation and pre-state capture; shared scene clones remain isolated.
The ordinary release dense transform measures **376.7154 ms** versus
**560.3352 ms** for the preserved v9b executable rerun: a descriptive **32.77%**
reduction on this fixture. Exact topology, unselected positions, selection,
undo, and save/reopen checks pass. The **100 ms target remains open**.
See [performance evidence](docs/PERFORMANCE.md#v10-cache-ownership-evidence--2026-10-31)
and [decision 0040](docs/decisions/0040-transform-digest-cache-ownership.md).

Status feedback now has a stable polite AccessKit live region, and the native
input recorder preserves interleaved clicks/keys with partial evidence and
process/foreground guards. Focused core, input-tool, and status tests pass.
Final-source workspace validation passes **551 Rust tests / 13 ignored**,
including **171 native-app tests / 10 ignored**; formatting and strict Clippy
pass. The final-release CLI passes **213 Python cases: 212 passed / 1 opt-in
native skipped**; generated references and release compilation pass.
Exact final-release headless/native measurements and binary hashes are
indexed in Progress. Native object Apply is **810.2791 ms**, Save
**1,132.5348 ms**, and numeric preview **200.2189 ms** (three-sample medians);
these scripted timings retain the open responsiveness and acceptance gates.
The v9b native capture retry timed out before input delivery; OS-input,
screen-reader/expert, presentation-FPS, and public-alpha gates remain open.
The v10 package identity and external acceptance requirements are recorded in
[Progress](docs/PROGRESS.md#v10-source-integration--2026-10-31).

## Historical v9b development build — 2026-10-31

The Windows x64 development artifact is `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v9b-20261031.zip`.
Use the adjacent `.zip.sha256` as the archive checksum authority and internal
`BUILD_INFO.json` for binary identity. CLI SHA-256 is
`38ce2cc1d060886deee2c14be5144406f8b6259ea6ba1d39b4187fb5f887b765`; app SHA-256 is
`4d91cbe83a2e221c5cb2bb02e5d60724b175a68c272daf84ddc76fb3cbd3a5f0`.

Source validation records **548 Rust tests passed / 13 ignored**, including
**169 native-app tests / 10 ignored**, and **207 Python cases: 206 passed / 1
opt-in native skipped**. Logs are `artifacts/rust-v9b-workspace.log` and
`artifacts/python-v9b-full.log`. The final save path passes nine digest-contract
and sixteen workflow tests (`artifacts/rust-v9b-save-focused.log`); formatting,
strict workspace Clippy, generated references, and release compilation pass
(`artifacts/clippy-v9b.log` and `artifacts/release-v9b.log`).

The exact-binary reports are
`artifacts/alpha-performance-after-v9b-20261031.json`,
`artifacts/alpha-performance-comparison-v9b-20261031.json`, and
`artifacts/native-performance-v9b-20261031.json`. Native default-cube startup is
576.096 ms and dense cold completion is 967.0713 ms (one sample each). Medians
are warm 32.3313 ms, orbit 32.3891 ms, numeric object preview 217.8002 ms,
object Apply 1,115.6957 ms, native Save 2,266.7846 ms, and small render
131.3003 ms. All preview/Apply/undo/save/reopen/render preservation checks pass.
These scripted calls exclude OS-input delivery, presentation FPS, screen-reader
acceptance, and the empty-scene startup budget. Save timing ends at viewport
device completion; reopen/digest parity is checked outside that timer.

Headless medians are source summary 193.6453 ms, viewport summary 441.8138 ms,
bounded snapshot 216.3959 ms, Save 2,636.2611 ms, and small render 369.7119 ms.
The comparison retains `contract_equal: true` at normalized hash
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`. The matched save investigation supports a
bounded 64 KiB buffer, while end-to-end save responsiveness remains open.
No save speedup or alpha latency pass is claimed.

The ordinary release single-mesh benchmark is
`artifacts/single-dense-mesh-v9b-20261031.json` (log with the same stem). One
selected interior vertex is translated on the sparse/reversed 103,041-vertex /
204,800-triangle fixture. Committed component-transform median is **580.1005
ms**; topology, unselected positions, selection, undo, and save/reopen digests
are preserved. `median_under_100ms` and `broad_roadmap_gate_complete` remain
false. This non-instrumented release record is the historical v9b component-edit
measurement; native preview and other edit types remain separate. Source
validation metadata and raw log hashes are consolidated in
`artifacts/validation-v9b-20261031.json`.

The fresh-package verification record is written to
`artifacts/verify alpha responsive-v9b 20261031/verification.json`.
Package acceptance requires checksum and manifest integrity, both binary hashes,
schema 21, the 92-command / 51-action / 143-entry registry, packaged Python
workflow and sample assets, native snapshot smoke, SDK/CLI snapshot parity,
human-guide launch, and hash-matched alpha evidence with equal normalized
contracts. The external record is authoritative for the extraction result.

The 100 ms committed-edit target, native input/FPS, screen-reader/expert review,
and supported public-alpha gates remain open.

## Historical verified v9 package — 2026-10-31

`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v9-20261031.zip` is the verified
Windows x64 development package. Its adjacent `.zip.sha256` file is the archive
checksum authority; `BUILD_INFO.json` records the packaged binary hashes. The
CLI SHA-256 is `8d39674e778a757129903dd54ac71abc992db68f5966b8b7e6807d1aa9ef4230`;
native app SHA-256 is `7d803b68db6f6556a7b4b946cc0cac275aedb974e32313922b519ab17dbaecf4`.
Fresh verification at
`artifacts/verify alpha responsive-v9 20261031/verification.json` confirms schema
21, 92 commands, 51 native actions, 143 registry entries, and
`public_alpha_gates_complete: false`.

V9 validation passed the full Rust workspace suite, including 169 native-app
tests / 10 ignored; Python ran 204 cases: 203 passed and one opt-in native case
skipped. Formatting, strict Clippy, generated references, release build,
native/headless measurements, binary hashes, and package extraction passed.
The native report `artifacts/native-performance-v9-20261030.json` (run on
2026-10-31; filename retained) records cold 1,017.4742 ms, warm
35.9706 ms, orbit 35.0438 ms, numeric preview 226.5616 ms, Apply 1,128.2191 ms,
Save stage 998.1142 ms, and small render 39.4547 ms. Headless evidence is
`artifacts/alpha-performance-after-v9-20261030.json`; its comparison at
`artifacts/alpha-performance-comparison-v9-20261030.json` reports
`contract_equal: true` with normalized hash
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
The 100 ms committed-edit target and native input/FPS/accessibility gates remain
open.

## Verified v7b evidence — 2026-10-30

V7b includes schema-checked keymap JSON exchange, broader synthetic
egui/AccessKit panel coverage, digest-contract correctness, indexed-triangle
parity, and the accepted native performance probe.

The historical verified Windows x64 package from the v7b milestone was
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v7b-20261030.zip`,
**29,733,837 bytes**, archive SHA-256
`c11b4d10822ba16eb26cf69d9d461aaec6c20ff98c0caa23c0fcc41c4fba4ad7`.
CLI SHA-256:
`1a11955ed8b26bbf65c9e810d519c0a3974a711f0ab87fb7f0e702aea2785333`;
app SHA-256:
`36b96daab42a5dfc46e8892fc8a95a99dfb38c6aec96bd000006f0dfa7a309e1`.
Fresh verification is
`artifacts/verify alpha responsive-v7b 20261030/verification.json`:
schema 21, 92 scene commands, 51 native actions, 143 registry entries, and
`public_alpha_gates_complete: false`.

V7b validation passed **539 workspace tests / 13 ignored**, including
**165 native-app tests / 10 ignored**; formatting, strict Clippy, release build,
and generated-reference checks passed. Python ran **201 cases: 200 passed /
one opt-in native skipped**. The package ships `tools/benchmark_native.py`
(harness SHA-256 `b8009649249b2ed921eb07deabe7a6425251e0554e404a447fc6cf3aeef9ee4e`).
Review-only native artifact `artifacts/agent-native-review-20261030.json`
has SHA-256 `ead3b22b9a96e19e389320fb462c60ac778816b88e93456c4f32ac3b084d85e`.

Accepted native evidence is `artifacts/native-performance-v7b-20261030.json`
on Windows 10 / RTX 3090 Ti / Vulkan. Main entry to first completion is
**1,242.4071 ms**, distinct from the **4.9141 ms** first-update stage. Dense
cold is **1,247.2098 ms**; medians are warm **303.5133 ms**, orbit **303.1289
ms**, numeric preview **509.7027 ms**, Apply **2,021.6853 ms**, Save/reopen
**1,362.3762 ms**, and small render **32.3485 ms**. Startup uses the default
cube; startup/cold are single samples and other values use three samples.
Completion includes ordinary UI update, viewport submission, and device wait,
excluding egui GPU composition and presentation. Scripted object-transform
calls do not establish OS input, presentation FPS, screen-reader acceptance,
or empty-scene startup. The provisional v7 ~50.275 s observation is not an
accepted baseline.

Accepted headless reports are
`artifacts/alpha-performance-after-v7b-20261030.json` and
`artifacts/alpha-performance-comparison-v7b-20261030.json`.
The comparison reports `contract_equal: true` with normalized hash
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
Medians are source summary **210.5209 ms**, viewport **520.4149 ms**, snapshot
**208.5218 ms**, Bevel add **1,228.6115 ms**, save **796.2967 ms**, and small
render **43.3913 ms**. These descriptive three-sample wall-clock comparisons
do not establish a broad speedup over v6 or a passing latency gate.

The earlier `artifacts/single-dense-mesh-digest-patch-20261029.json`
diagnostic records a **795.2155 ms** mesh-component transform and **179.8391 ms**
post-content digest on the sparse/reversed 103,041-vertex / 204,800-triangle
fixture, with cleanup, undo, save/reopen, selection, and digest parity. It is a
separate source diagnostic. Indexed-triangle parity covers bitwise, sparse,
and error cases; the integrated extraction path has been measured by the
accepted v7b reports. No isolated extraction speedup is claimed.

## Historical v8 source integration — 2026-10-30

V8 added three isolated source changes after v7b: Properties builds component
inventories only for an open dropdown or boundary-selection action; viewport
material matching compares borrowed resolved materials before allocating; and
object-transform transactions skip irrelevant selection-set pruning and patch
the cached digest for one changed object, with a conservative fallback.
Focused tests passed: **8 digest-contract tests** and **4 viewport material/cache
tests**. V8 validation passed **547 workspace tests / 13 ignored**,
including **169 native-app tests / 10 ignored**; formatting, generated-reference
checks, and strict Clippy passed. Logs are `artifacts/roadmap-v8-rust.log` and
`artifacts/roadmap-v8-clippy.log`. Historical raw reports are
`artifacts/native-performance-v8-20261030.json`,
`artifacts/alpha-performance-after-v8-20261030.json`, and
`artifacts/alpha-performance-comparison-v8-20261030.json`. The v8c package was
fresh-verified at `artifacts/verify alpha responsive-v8c 20261030/verification.json`;
its binaries differ from v9. V9 adds the single-command component-transform
validation fast path, exact-byte buffered saves, and guarded Windows click
dispatch. The current digest-contract suite has nine tests, and the OS-input
helper suite has seven; neither establishes real workflow acceptance.


---

## 0. Product contract

### 0.1 Vision

- [ ] A person can model, assign a PBR material, animate a deformation, and render a useful image without leaving EZEE 3D.
- [ ] A person familiar with Max, Maya, or Blender can select a matching keymap and begin using the application without relearning the basic transform and component-editing workflow.
- [ ] An agent can perform the same work through a documented, typed, deterministic API without clicking the UI or guessing screen coordinates.
- [x] A scene can be inspected, edited, saved, rendered, and replayed headlessly. `examples/agent_workflow.py`, `python/tests/test_agent_workflow.py`, and the modeling-workflow verifier cover the complete sequence with digest/render comparisons.
- [ ] The application remains understandable: small core, explicit data, inspectable commands, few hidden states, and no mandatory cloud service.

### 0.2 First-release promise

The first public alpha is successful when a user can:

1. Create a primitive, navigate the viewport, and select objects, vertices, edges, and faces.
2. Perform reliable extrude, inset, bevel, loop cut, weld, bridge, delete, and transform operations.
3. Add and reorder a small set of non-destructive modifiers.
4. Assign a PBR material and see it in a real-time viewport.
5. Render a still with the offline ray tracer.
6. Keyframe transforms and mesh deformations with shape keys.
7. Save and reopen a versioned project file.
8. Repeat all of the above through the CLI, Python SDK, and agent protocol.

### 0.3 Principles

- [ ] **Human first:** direct manipulation, readable feedback, forgiving selection, and familiar terminology.
- [ ] **Agent first:** every meaningful operation has a stable command, schema, result, and error.
- [ ] **Deterministic:** identical project, command sequence, and seed produce equivalent results.
- [ ] **Non-destructive by default:** modifiers and animation data remain editable until the user explicitly applies or collapses them.
- [ ] **Inspectable:** the scene, evaluated result, selection, dependencies, and command history can be queried.
- [ ] **Fast feedback:** viewport operations respond immediately; expensive work reports progress and can be cancelled.
- [ ] **Portable:** projects do not require a running database or external service.
- [ ] **Small surface area:** postpone features that do not strengthen the core modeling-to-render workflow.

### 0.4 Explicit non-goals for the first release

- [ ] Full parity with 3ds Max, Maya, or Blender.
- [ ] A general-purpose character rigging and skinning suite.
- [ ] Fluid, cloth, hair, smoke, or destruction simulation.
- [ ] A node-based compositing application.
- [ ] A marketplace, account system, cloud asset library, or telemetry requirement.
- [ ] Every file format; use glTF for interchange and a native project format for complete fidelity.
- [ ] A plug-in ABI before the core data model and command protocol are stable.

---

## 1. Decisions to lock before implementation

Record the decision, date, alternatives considered, and consequences in `docs/decisions/`.

- [x] Project name, executable name, repository license, and contribution policy. `Cargo.toml`, `README.md`, `LICENSE`, and `CONTRIBUTING.md` define EZEE 3D, `ezee`/`ezee-app`, MIT, and the shared-core contribution/check policy.
- [x] Minimum supported Windows version; decide whether macOS and Linux are alpha targets or later targets. Decision 0048 adopts Windows x64 as the native candidate floor, with Windows 10 Pro 22H2 (build 19045) as the reference host; Linux headless remains experimental and Linux/macOS native UI are deferred until their acceptance matrices exist.
- [x] Rust toolchain channel and pinned toolchain file. `rust-toolchain.toml` pins Rust 1.88.0 with rustfmt/Clippy; the locked workspace checks use it.
- [x] Workspace layout: `core`, `geometry`, `scene`, `animation`, `render`, `ui`, `cli`, `python`, `mcp`, and `tests` crates or equivalent modules. `Cargo.toml` defines `ezee-core`, `ezee-cli`, and `ezee-app`; geometry/scene/animation/render modules live in core and Python/MCP in `python/ezee/`.
- [x] Native project extension `.ezee`; schema 9 adds persisted Bevel masks after schema 8 vertex selection, schema 10 adds typed Array and Solidify modifiers, schema 11 adds typed Catmull-Clark Subdivision, schema 12 adds typed Weighted Normal and optional corner normals, schema 13 adds ordered material slots and optional face assignments, schema 14 adds named component selections, schema 15 embeds managed imported images, schema 16 adds persisted Bevel miter/clamp settings, schema 17 adds optional Bevel profile curves, schema 18 adds explicit Bevel boundary policies, schema 19 adds an editable XForm modifier, schema 20 adds typed modifier/material property tracks, schema 21 adds Simple Deform, and schemas 1 through 20 migrate on open, preserving older files until an explicit save.
- [x] Coordinate system, units, up axis, handedness, and transform conventions. Right-handed, meters, Z up, XYZ Euler degrees at the API; positive object scale and no shear. See decision 0001, `docs/MODELING_TRANSFORMS.md`, and transform/viewport regression tests.
- [x] Color management standard, working space, display transform, and texture color-space rules. Decision 0049 defines the working primaries, RGB picker and texture conversions, PNG display transform, and linear EXR output. Core and Vulkan pixel checks are recorded there.
- [x] Topology representation and policy for non-manifold, degenerate, and self-intersecting geometry. Decisions 0001 and 0050 document persisted polygon loops, derived adjacency and refusal boundaries; global surface-intersection detection and repair remain deferred. The release CLI accepted the triangle and rejected the degenerate and non-manifold fixtures as editable and renderable.
- [x] Real-time viewport backend and offline ray-tracing backend. Decision 0052 records the implemented wgpu raster viewport and headless CPU tracer, their evaluation targets, and verification.
- [x] Python embedding strategy: out-of-process SDK first, embedded interpreter later if justified. The synchronous/asynchronous SDK uses headless stdio or the explicit local editor bridge; client/MCP/native tests exercise both.
- [x] Agent transport: local JSON-RPC over stdio, MCP adapter, and a stable versioned schema.
- [x] Optional live-editor transport: token-authenticated JSON-RPC over loopback TCP, discovered only through an explicit descriptor.
- [x] Crash-reporting and log-redaction policy; default to local-only diagnostics. Decision 0051 and `docs/SUPPORT_POLICY.md` specify what stays local and what a user can safely share. Automated redaction and public support contacts remain open.

### Recommended initial choices

- [x] Rust stable, workspace managed with Cargo.
- [x] `wgpu` for GPU access, `winit` for the window, and `egui` for the first UI layer.
- [ ] `glam` for math, `serde` for schemas, `tracing` for diagnostics, and generational IDs for stable references.
- [x] A typed half-edge or BMesh-like editable topology layer, separated from render meshes. The [editable topology](docs/MODELING_TOPOLOGY.md#editable-topology-representation) derives typed directed half-edges from polygon loops; render triangles are a separate extraction. The [ring regression](artifacts/topology-representation-20261208.json) verifies the editable representation.
- [x] glTF 2.0 import/export for the supported interchange subset; a versioned native project format for lossless scenes.
- [x] A rasterized GPU viewport first; a separate CPU/GPU path-tracing module for final renders. [Decision 0052](docs/decisions/0052-viewport-and-final-render-backends.md) selects wgpu rasterization and a separate CPU final renderer; the GPU final backend remains optional future work.
- [x] A local command service powers the CLI, Python SDK, and MCP adapter through the same command path; the UI calls the same core in process.
- [x] The native UI can opt into the same command service through a UI-thread-owned bridge; headless clients remain the default.

---

## 2. Repository and development foundation

### 2.1 Repository setup

- [ ] Create a Git repository with `main`, feature branches, and a short contribution guide.
- [x] Add `README.md` with the product contract, build instructions, and a screenshot placeholder. The README includes build/portable-launch instructions, current limitations, and original native captures.
- [x] Add `LICENSE`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, and issue templates. The contributor guide links the conduct policy and the bug and feature templates; a public support contact is still a release decision.
- [x] Add `rust-toolchain.toml` and a reproducible build profile. The pinned toolchain and Cargo.lock are used by CI and portable release builds; byte-for-byte reproducible binaries are not claimed.
- [x] Add `.editorconfig`, `rustfmt.toml`, `clippy` configuration, and a pre-commit or CI check script. `.github/workflows/ci.yml` runs rustfmt, strict workspace Clippy, tests, and generated-reference checks; the agent-snapshots validation logs record local passes.
- [x] Add `docs/`, `examples/`, `assets/`, `tests/fixtures/`, and `benchmarks/` directories. The interactive benchmark consumes the checked-in cube fixture from `tests/fixtures/`; `benchmarks/README.md` describes how to reproduce it.
- [x] Define an asset policy for test models, HDRIs, fonts, and sample textures. `docs/ASSETS.md` records original procedural fixtures/captures and requires provenance and redistribution terms for external assets.

### 2.2 Continuous integration

- [x] Build debug and release binaries on the supported platform. The CI workflow builds the Windows workspace in debug and release profiles; the retained candidate also contains matched `ezee.exe` and `ezee-app.exe` products.
- [x] Run formatting, linting, unit tests, integration tests, schema checks, and documentation checks. The [Windows quality record](docs/acceptance/QUALITY_CHECKS_20261208.md) documents the local passes and opt-in skips.
- [x] Build the CLI and run a headless smoke test in CI. `.github/workflows/ci.yml` builds the CLI and runs new/run/validate plus Python modeling/material/texture fixtures; local subprocess tests verify the same binary path.
- [x] Open a project, execute a command script, save, reopen, and compare a scene digest. Core workflow tests, `python/tests/test_agent_workflow.py`, and the modeling-workflow verifier cover save/reopen and journal replay.
- [x] Render a small deterministic fixture and compare a perceptual image hash with a tolerance. The seeded 64 x 48 render regression in `crates/ezee-core/tests/render.rs` checks a fixed 192-bit reference (two-bit allowance) and rejects a shifted-camera control.
- [x] Record build artifacts and test logs for failed jobs. CI retains the step logs and uploads `artifacts/` with `if: failure()`; portable validation also records local logs and verification JSON.
- [x] Add performance benchmarks for mesh edits, modifier evaluation, selection, and render startup. `benchmarks/interactive_operations.py` checks and times all four via the public SDK, including render-job acknowledgment. Five release samples are in `artifacts/interactive-operations-20261208.json`. Presented FPS and time to first visible change remain separate gates.

### 2.3 Engineering conventions

- [ ] Use explicit units and names in public APIs; avoid ambiguous `value`, `data`, and `thing` fields.
- [ ] Return structured errors with a stable error code, human message, path to the failing field, and suggested fix.
- [ ] Keep UI code from mutating scene data directly; route changes through commands and transactions.
- [ ] Require a test for every public command and every topology operation edge case.
- [ ] Document complexity and invalidation behavior for expensive operations.

---

## 3. Core scene and data model

### 3.1 Identity and ownership

- [ ] Define stable UUIDs for scenes, collections, objects, meshes, vertices, edges, faces, materials, modifiers, actions, keyframes, cameras, and lights.
- [ ] Define generational handles for fast internal references and UUIDs for persisted/API references.
- [ ] Define ownership rules for linked data, instanced meshes, duplicates, and deleted entities.
- [x] Define how an API command behaves when an ID is stale, missing, or belongs to another scene. Typed missing-ID errors and project/revision guards reject the write atomically; workflow, journal, component, and SDK recovery tests cover stale IDs and undo branches.
- [x] Add a scene revision number that changes after each committed transaction.

### 3.2 Scene graph

- [ ] Implement scenes, collections, objects, parent-child relationships, visibility, selection, and local/world transforms.
- [ ] Implement mesh, curve, camera, light, empty, and instance object types in the schema, even if some are initially display-only.
- [ ] Implement object linking and instancing without silently duplicating mesh data.
- [ ] Implement local and world transform decomposition with documented shear behavior.
- [ ] Implement units, grid settings, snapping settings, and viewport display flags.
- [ ] Implement dependency graph nodes for object links, modifiers, constraints, animation, and render dependencies.

### 3.3 Editable mesh topology

- [x] Implement vertices, directed half-edges, edges, loops, faces, and face holes or document that holes are deferred. The editable representation stores one ordered loop per face; face holes are explicitly deferred and documented in `docs/MODELING_TOPOLOGY.md`.
- [ ] Support boundary, manifold, non-manifold, isolated, degenerate, and invalid topology states.
- [x] Preserve stable component IDs where an operation can do so; return explicit face lineage and edge split mappings when it cannot.
- [x] Implement mesh validation with machine-readable findings and a human-readable report; source/evaluated/raw reports share stable codes, affected IDs, suggestions, and CLI/native/Python/MCP access. Global surface intersections and automatic repair remain deferred; see `docs/MESH_DIAGNOSTICS.md`.
- [ ] Implement normals, tangents, smoothing groups or equivalent sharp-edge flags, and material indices.
- [x] Implement a render-mesh extraction path separate from the editable topology representation.
- [x] Add cube, open-strip, closed-ring, non-manifold-edge, and invalid-operation fixtures.
- [x] Add dedicated triangle, ngon, open-box, pole, and degenerate-face fixture files in `examples/mesh-fixtures/`, with deterministic validity and affected-ID regression checks.

### 3.4 Serialization

- [x] Define the native project schema and version it from day one; schema 2 adds edge selections, schema 3 adds modifier stacks/watermarks, schema 4 adds shared PBR channels, schema 5 adds UV0/texture references, schema 6 adds animation tracks/current frame, schema 7 adds playback range/FPS plus key interpolation, schema 8 adds vertex selection, schema 9 adds Bevel edge/vertex masks, schema 10 adds typed Array and Solidify modifiers, schema 11 adds typed Catmull-Clark Subdivision, schema 12 adds typed Weighted Normal and optional corner normals, schema 13 adds ordered material slots and optional face assignments, schema 14 adds persistent named component selections, schema 15 embeds managed image payloads, and schema 16 adds Bevel miter/clamp settings, schema 17 adds optional Bevel profile curves, schema 18 adds explicit Bevel boundary policies, schema 19 adds an editable XForm modifier, schema 20 adds typed modifier/material property tracks, and schema 21 adds Simple Deform.
- [x] Serialize stable object/component IDs, topology, modifiers, shared materials, transform tracks, modifier/material property tracks, shape-key targets/keyframes, selection, transforms, render settings, current frame, and revision; keymap preferences remain session-local.
- [x] Add migrations for every schema change that reaches a saved project.
- [x] Support autosave and recovery copies with clear user-visible locations.
- [x] Make texture paths relative to the project and report missing assets without destroying scene data.
- [x] Add a stable scene digest for tests, caching, and agent verification.

### Acceptance gate

- [x] A headless test creates a scene, edits a mesh, saves it, reopens it, and produces the same scene digest.
- [x] A stale face or split-edge reference returns a structured error rather than editing an unintended component.
- [x] A project from schema 1 through 20 migrates in memory to schema 21; schema 1 through 8 files without masks preserve all-edge behavior, schema 9 files preserve Mirror and Bevel data, schema 10 files preserve Array and Solidify data, schema 11 files preserve Subdivision data, schema 12 files preserve object-material fallback while gaining slots, schema 13 files gain an empty named-selection map, schema 14 files gain an empty managed-image map, schema 15 files gain Auto miter and disabled overlap clamping, schema 16 files gain no profile curve, schema 17 files gain closed-only Bevel boundary policy, schema 18 files preserve their data while gaining XForm support, schema 19 files gain empty property tracks, schema 20 files retain their data with Simple Deform support, and unknown versions give an unsupported-version error.

---

## 4. Human interface foundation

### 4.1 Layout and interaction model

- [x] Create a familiar four-region default layout: viewport, outliner, properties/editor, and timeline.
- [x] Expose editable playback start/end/FPS controls in the timeline and clamp frame stepping to the saved range.
- [x] Provide a workspace selector with persisted named layouts, panel visibility, width/height controls, reset, atomic save/load, and backup protection. Full free-form dockable panels, tabs, and splitters remain open.
- [x] Add a status bar showing selection mode, transform orientation, snapping state, units, current frame, auto-key state, active tool, and operation hints. Component Local/World orientation and session-local increment snapping have native controls; further orientation modes remain open.
- [x] Add a command search/action palette for every shipped native action, with case-insensitive search, descriptions, and the active Max/Blender/Maya shortcut. The shared catalog is also exposed through `registry.discover`; see Section 10.1 for remaining generation work.
- [x] Add a viewport context menu that reuses the native action catalog, descriptions, active-profile shortcuts, and action dispatcher used by the action palette. The same catalog is exposed through the generated public registry reference.
- [x] Add a non-modal operation panel for Extrude, Inset, Loop Cut, Bevel selection, and Bevel all-edges numeric values, segments/profile, Reset values, selection guidance, and Apply confirmation.
- [x] Preview modeling operations in the viewport using cached disposable transactions, exact Apply geometry/IDs, Escape/Close cancellation, atomic Save, agent-write guards, and native/Rust coverage. Loop cuts support hover placement, pre-commit pointer sliding and distance offsets; existing-edge slide has a reversible numeric panel. Falloff and expensive-operation progress remain open.
- [ ] Support keyboard focus traversal and screen-reader-friendly labels for core controls. AccessKit names and focus outlines now cover toolbar/project/timeline/Help, command search, primitive/operation parameters, and the latest properties/outliner/viewport actions. `properties_and_viewport_action_controls_publish_names_and_focus` covers the new synthetic tree/focus regression. The wider control audit and native NVDA/Narrator/Windows-input acceptance remain open; see `docs/ACCESSIBILITY.md`.
- [x] Add accessible semantics to the compact viewport axis widget: descriptive
  Top/Bottom/Front/Back/Left/Right/User labels, Button roles, visible focus,
  Enter/Space activation, and Tab traversal. Camera immutability remains
  covered by the focused widget tests; see
  `docs/acceptance/VIEWPORT_AXIS_WIDGET_REPORT.md`.

### 4.2 Viewport navigation

- [x] Orbit, pan, dolly/zoom, and frame selected follow the active Max, Blender, Maya, or EZEE navigation profile; framing uses the current animated/evaluated geometry.
- [x] Add explicit Frame All and orthographic/perspective actions through buttons, the command palette, and all shipped presets (`Home` and `5`); camera regression tests cover visible/hidden bounds, previews, projection, and component picking.
- [x] Named views: top, bottom, front, back, left, right, camera, and user view, available from the viewport controls and command palette; axis views use a stable orthographic projection and Camera uses the saved render camera.
- [x] Mouse-button navigation profiles that can be adjusted without changing the command keymap. Max, Blender, Maya, and EZEE presets round-trip through the session override contract; see `docs/acceptance/KEYMAP_MOUSE_NAVIGATION_REPORT.md`.
- [x] View cube or compact axis widget with clickable faces. The compact
  widget routes named-view intents through the existing viewport path and has
  accessible labels, focus, and keyboard activation; see
  `docs/acceptance/VIEWPORT_AXIS_WIDGET_REPORT.md`.
- [x] Grid, axes, and floor overlays with independent session-local visibility
  controls and accessible labels; guides, safe area, and additional overlay
  policies remain open. See
  `docs/acceptance/VIEWPORT_OVERLAYS_REPORT.md`.
- [x] X-ray, wireframe, solid, material preview, cavity/outline, and bounded
  asynchronous CPU rendered preview options. Rendered preview supports both
  projections and uses Material Preview during drafts or conflicting effects;
  see `docs/acceptance/VIEWPORT_DISPLAY_MODES_REPORT.md`.
- [x] Camera clipping controls and safeguards against losing the scene in very large or small units. Session-local Near/Far controls, adaptive clipping, clipping-aware picking, bounded zoom, and framing recovery are covered in `docs/acceptance/VIEWPORT_CAMERA_CLIPPING_REPORT.md`; focused app tests pass **6/6**.

### 4.3 Selection and feedback

- [x] Object, vertex, edge, and face selection modes with viewport picking and explicit ID lists.
- [x] Border and element selection modes. Object-mode box selection now updates the persisted multi-object set; component crossing, lasso, circle, paint, and click modes cover vertex, edge, and face workflows.
- [x] Click and box selection in vertex/edge/face modes, with replace/add/subtract gestures, visible-only/select-through behavior, cancellation, undo/redo, and tests across all four profiles. Object-mode box selection now chooses one frontmost enclosed object through the active-object path; multi-object selection remains planned.
- [x] All, None, Invert, Grow, Shrink, Linked, and edge Boundary/Loop/Ring through native controls and the shared `selection.modify_components` command. Source-ID validation, dry-run, undo/redo, persistence, and replay have focused coverage; see `docs/MODELING_SELECTION.md`.
- [x] Lasso component selection with a freehand polygon, visible-only/select-through,
  replace/Shift-add/Ctrl-subtract, cancellation, no-op detection, and one undo step.
- [x] Circle, paint, and crossing component selection with replace/add/subtract,
  visible/select-through, cancellation, and one undo step. Deterministic
  minimum-hop shortest paths support vertex and edge endpoint pairs through
  typed commands and the native action. Multi-object and face paths remain
  open; see `docs/MODELING_SELECTION_CROSSING.md` and
  `docs/MODELING_SELECTION_SHORTEST_PATH.md`.
- [x] Active element versus selected elements with clear visual distinction.
- [x] Make box-selection occlusion visible and configurable with a Select through toggle and rectangle label, using the current source cage and a shared BVH. Click picking remains visible-only; an independent backface filter remains planned.
- [x] Selection sets or named component sets for repeatable modeling and agent use. Named source vertex/edge/face sets are persisted in schema 14, exposed through the native Properties panel, Python, JSON-RPC, generated commands, and MCP, and invalidated atomically when topology retires a member ID.
- [x] Persistent tooltips and a compact operation history with undo/redo labels.
- [x] Highlight preselection and explain why a component cannot be selected or edited. Session-local object/vertex/edge/face targets use stale-state guards and deterministic rejection reasons; see `docs/acceptance/PRESELECTION_FEEDBACK_REPORT.md`.
- [x] Exercise real egui pointer/key events for component selection, Shift toggles, empty-space behavior, axis transforms, navigation, focus loss, Escape, and undo/redo in all shipped presets.
- [x] Share pending-transform poses between viewport rendering, component hit testing, visible vertex markers, and framing without committing drafts.
- [x] Add current-frame pose editing and an explicit session-local auto-key policy: gizmo/numeric edits can create or replace the current-frame transform key, while auto-key off edits only the base transform.

---

### 4.4 Document safety and preferences

Evidence: `crates/ezee-app/src/session.rs` tests, native Open/Close guard code,
and `docs/decisions/0004-native-document-and-materials.md`.

- [x] Track the saved content digest separately from the editable path field and document allocation/revision state.
- [x] Include transform, modifier, and material numeric drafts in the dirty indicator.
- [x] Validate all pending drafts as one save transaction; a failed draft or disk write leaves live content/history unchanged.
- [x] Show a blocking Save/Discard/Cancel modal before replacing or closing a dirty document.
- [x] Keep the current document path separate from a queued Open target; reject saving over the target in the guard dialog.
- [x] Preserve the current document when a target cannot be opened.
- [x] Persist the selected Max/Blender/Maya keymap in validated, versioned local settings with a backup.
- [x] Keep development smoke captures isolated from normal preference files unless an explicit settings path is supplied.
- [x] Guard live-agent writes while native drafts or document dialogs are pending; reject native `project.open` while dirty; allow reads and dry runs for recovery.
- [x] Render live-agent requests from committed scene snapshots so a preview cannot mutate native revision or drafts.
- [x] Publish a token-authenticated bridge descriptor atomically and remove it on clean exit; refuse descriptor collisions and bound clients, queue, and packet size.
- [x] Automate real pointer/keyboard confirmation, cancellation, and failed-save flows on every supported native platform. The [Windows x64 acceptance run](docs/acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md) verified Cancel, Escape, failed Save, recovery, and Discard on the only packaged native target.
- [x] Add an editable shortcut override layer. The native editor supports per-profile key edits, unbinding, conflict explanations with one-click unbind, reset-to-preset, and atomic persistence in a separate `keymap-overrides.json`; first-launch profile selection is implemented, while the broader onboarding/accessibility gate remains in Milestone 7.
- [x] Add timed autosave, crash recovery discovery, and recovery UI.

## 5. Familiar input presets

The keymap is a data file, not hard-coded UI behavior. A preset changes default bindings and terminology; every command remains searchable and remappable. Shortcuts below are an initial compatibility target and should be verified against the chosen application versions before shipping.

### 5.1 Preset architecture

- [x] Define a `KeymapPreset` schema with name, version, bindings, mouse navigation, selection semantics, tool activation, and conflict policy.
- [x] Ship `Max`, `Blender`, `Maya`, and `EZEE` presets.
- [x] Let users choose a preset at first launch and change it later without losing custom overrides.
- [x] Store user overrides separately from shipped presets so updates do not overwrite them.
- [x] Show duplicate-binding conflicts and a one-click unbind action in the keymap editor. Full unreachable-command and context-precedence analysis remains planned.
- [x] Validate binding contexts at profile import, merge, and user-override
  boundaries. The shipped `any`/`mesh` contexts are normalized and unknown or
  whitespace-bearing values reject atomically; Max, Blender, Maya, and EZEE
  round trips remain intact. Focused keymap/session coverage passes **18**.
- [x] Support modifier chords, mouse buttons, wheel actions, double-click, and
  tool-hold bindings. Portable pointer records validate modifier/context scope,
  hold bounds, canonical keys, duplicate conflicts, round trips, and atomic
  rejection; focused keymap coverage passes **20**.
- [x] Support validated per-context bindings: object, mesh, mesh component, UV,
  animation, node, material, text field, and viewport navigation. The keymap
  resolver accepts the expanded context set, treats `mesh` as the parent of
  `mesh_component` for keyboard and pointer conflict scopes, and preserves
  atomic import/merge/override behavior. Focused keymap/session coverage now
  passes **21** tests; runtime native acceptance for each context remains open.
- [x] Add a versioned JSON import/export format for effective keymaps. Imports
  are atomic, validate actions/chords/contexts against the shipped presets,
  accept one or more profiles, and keep a `.bak` beside replaced exports;
  the editor exposes draft import/export and Reset preset. See
  `docs/KEYMAPS.md`.

### 5.2 Initial compatibility table

| Intent | 3ds Max-style preset | Blender-style preset | Maya-style preset | EZEE fallback |
|---|---|---|---|---|
| Select tool | `Q` | left click / select tool | `Q` | action palette |
| Move | `W` | `G` | `W` | `W` |
| Rotate | `E` | `R` | `E` | `E` |
| Scale | `R` | `S` | `R` | `R` |
| Edit/component mode | `Tab` | `Tab` | `F8` | `Tab` |
| Vertex mode | `1` | `1` | `F9` | `1` |
| Edge mode | `2` | `2` | `F10` | `2` |
| Face mode | `4` | `3` | `F11` | `3` |
| Extrude | assigned modeling shortcut/tool | `E` | `Ctrl+E` | `E` |
| Inset/offset | assigned modeling shortcut/tool | `I` | assigned modeling shortcut/tool | `I` |
| Bevel | assigned modeling shortcut/tool | `Ctrl+B` | assigned modeling shortcut/tool | `Ctrl+B` |
| Loop cut/insert loop | assigned modeling shortcut/tool | `Ctrl+R` | Insert Edge Loop tool | `Ctrl+R` |
| Delete | `Delete` | `X` / `Delete` | `Delete` | `Delete` |
| Duplicate | `Ctrl+V` or user binding | `Shift+D` | `Ctrl+D` | `Shift+D` |
| Undo / redo | `Ctrl+Z` / `Shift+Z` | `Ctrl+Z` / `Shift+Z` | `Ctrl+Z` / `Ctrl+Y` | `Ctrl+Z` / `Ctrl+Y` |
| Frame selected | `Z` or assigned view command | numpad `.` | `F` | `F` |
| Isolate selection | `Alt+Q` | `/` | assigned isolate command | `Alt+Q` |

The table is a starting target, not a claim that one shortcut can satisfy every context. When a native application uses a menu, tool shelf, or version-specific assignment instead of a universal shortcut, EZEE should provide the familiar command name and an editable default binding.

### 5.3 Keymap acceptance tests

- [x] A new user can switch presets and immediately see the active preset in the status bar.
- [x] Core shipped operations are reachable by mouse through the toolbar/context menu and by action search even when a shortcut is unbound.
- [x] A conflicting binding produces a visible explanation and a one-click unbind option.
- [x] A saved application settings directory reopens with the intended keymap reference and user overrides. Project-embedded keymap references remain planned.
- [x] Automated egui interaction tests cover the same selection, transform, navigation, cancellation, and undo task through all four compatibility presets.
- [x] Automate the complete modeling fixture (including extrude, inset, bevel, and loop cut) through all three presets and native OS pointer/keyboard events. The [same-build Windows matrix](docs/acceptance/PROFILE_MODELING_MATRIX_20261208.md) verified visible previews, four native commits and seven observed Undo transactions per preset, restoring the original content and selection. It does not establish expert usability or exact cross-preset numeric equality; see the precision note in the report.
- [x] Native keymap resolution tests cover reachable/contextual bindings and unique shortcuts for Max, Blender, and Maya profiles.
- [x] Run a bounded real-Windows smoke against the rebuilt editor: switch
  among 3ds Max, Blender, and Maya, confirm the visible status-bar profile, and
  route Max `R`, Blender `G`, and Maya `W` to the expected native transform
  tools without mutating the scene. Evidence: `docs/acceptance/KEYMAP_NATIVE_SMOKE_20261121.md`.

---

## 6. Modeling tools

Every tool should have interactive viewport behavior, numeric input, undo, a command schema, a Python wrapper, a CLI example, and edge-case tests.

### 6.1 Core transforms and component operations

- [x] Add deterministic plane grids, capped/open cylinders, and UV spheres beyond the cube, with source UV0, bounded dimensions/counts, native + Create/F3 numeric controls, generated Python/CLI/MCP commands, async handles, atomic validation, undo, persistence, replay, and a shaded sample. See `docs/MODELING_PRIMITIVES.md`.

- [ ] Move, rotate, scale, pivot placement, transform orientation, and transform center.
- [x] Add source-component Move/Rotate/Scale with local/world axes, unique-vertex center or explicit pivot, native numeric/gizmo previews, shape-key target propagation, and shared CLI/Python/MCP commands. Object pivot editing and additional center/orientation modes remain open.
- [x] Numeric entry, increment snapping, axis/planar Move constraints, and session-only Repeat Last Operation with current selection, captured parameters, Shift+R, pending-edit guards and one undo step. Visible-source vertex, edge and surface snapping are implemented for axis/plane Move; saved device preferences retain their settings.
- [x] Add XY/XZ/YZ Move gizmo planes for object and component/shape-target
  edits, captured channel solving, increment snapping, World/Local component
  bases, stale-selection/frame guards, cancellation, Auto-key and history.
  See `docs/TRANSFORM_PLANAR_HANDLES.md`. Additional constraints remain open;
  Repeat Last is complete as recorded above.
- [x] Add configurable native handle increment snapping for Move, Rotate, and
  Scale, quantized from the drag start, with World/Local component edits,
  cancellation, Auto-key, one-step history, and all-preset pointer-event tests.
  Exact numeric fields remain exact; visible-source vertex snapping is complete.
  Absolute world-grid, source-edge/source-surface snapping and persisted snap
  settings are implemented as recorded above. See
  `docs/TRANSFORM_SNAPPING.md`, `docs/VERTEX_SNAPPING.md` and `docs/GRID_SNAPPING.md`.
- [x] Add deterministic selected-vertex merge-by-distance/weld with stable representative IDs, UV/topology remapping, non-planar face triangulation, atomic rollback, undo/dry-run, and CLI/Python/MCP command coverage. Align, mirror, and split remain open; typed normal recalculation is complete below.
- [x] Add typed `mesh.flip_normals` for complete selected face regions, reversing
  face winding and UV corner order while clearing derived corner normals. IDs
  and allocator state remain stable; partial shared-region requests reject
  atomically and undo/redo are covered. See `docs/MODELING_NORMALS.md`.
- [x] Add typed `mesh.recalculate_normals` to rebuild deterministic authored
  corner normals without changing topology, UV0, selection, IDs, or allocator
  state. Invalid meshes reject atomically; undo/redo and generated surfaces are
  covered. See `docs/MODELING_NORMALS.md`.
- [x] Delete vertices, edges, faces, and loose vertices with predictable incident-face cleanup and removed component IDs; standalone loose edges are not represented by the polygon-loop kernel.
- [x] Bridge two complete boundary loops with deterministic shortest alignment,
  unequal-count strips, twist, spans, middle-ring taper, UV/material propagation,
  atomic preview/Apply, undo/redo, save/reopen, journal replay, native controls,
  Python, CLI, and MCP coverage. See `docs/MODELING_BRIDGE.md`.
- [ ] Separate selected geometry, detach, attach, and convert between object and component data.
- [x] Detach or copy selected source faces into a new object and attach
  explicit objects into a target, preserving transforms and corner/material
  data, with shape-target partitioning, modifier validation, explicit evaluated
  baking, native previews, and shared Python/CLI/MCP contracts. See
  `docs/decisions/0027-detach-attach.md`. General object-type conversion remains
  separate work.
- [x] Freeze/reset all or selected Translation/Rotation/Scale groups, with explicit current-frame animation baking/clearing, retained sampled channels and editable final XForm compensation.
- [x] Add non-destructive full-TRS Freeze through a final editable XForm and
  explicit Reset to identity, with transform-animation bake/clear gates,
  retained shape animation, native previews, history, save/reopen, journal
  replay, and shared Python/CLI/MCP commands. Selective channel application and
  custom object pivots remain separate work. See `docs/TRANSFORM_FREEZE_RESET.md`.

### 6.2 Required polygon tools

- [ ] Complete the remaining advanced extrude variants and constraints. Region,
  individual-face normals, and the object-local extrude-to-target workflow are
  implemented; broader surface/constraint policies remain open.
- [x] Extend region extrusion with individual-face normals and explicit normalized
  object-local directions, shared native preview controls and agent commands,
  UV/material/lineage propagation, atomic errors, history, persistence, and replay.
  See `docs/MODELING_EXTRUDE_INSET.md`.
- [x] Add `mesh.extrude_to_target` for a planar face and object-local target
  point, with projected normal distance, topology/material/UV propagation,
  finite/tangential/non-planar rejection, undo/redo, and generated
  Rust/Python/MCP/reference surfaces. Focused core coverage passes **2/2**;
  see `docs/MODELING_EXTRUDE_TO_TARGET.md`.
- [x] Inset by distance or percentage, with individual faces and connected coplanar
  convex regions, retained cap tessellation, native controls, generated agent
  commands, attribute propagation, atomic validation, history, persistence, and replay.
  Concave/nonplanar regions and holes remain open.
- [x] Implement the first truthful bevel slice: all source edges, numeric width, one segment, midpoint profile, closed manifold input, destructive command, evaluated modifier, apply, and viewport/render visibility.
- [x] Add a first selected-edge bevel slice: disjoint convex interior edges on closed manifold meshes, one segment, midpoint profile, UV propagation, topology lineage, native Edge mode, CLI/JSON-RPC, Python, and MCP coverage.
- [x] Extend selected bevel to connected edge runs and complete three-edge corner miters, selected vertices, and source-derived topology mappings with atomic rollback.
- [x] Extend bevel to bounded multiple segments (1–16), scalar profiles (0.05–0.95), rounded edge strips, profile controls, native smoke coverage, and atomic rollback.
- [x] Add parameter-driven viewport preview for all-edge and selected-edge/vertex bevel, including invalid-input feedback and cancellation.
- [x] Add bounded selectable miter modes (`Auto`, `Patch`, `Sharp`) and
  optional uniform overlap clamping to destructive and non-destructive edge
  bevels, with effective-width reporting, schema migration, native previews,
  and shared SDK/CLI/MCP contracts. Custom profiles have a separate bounded contract below.
- [x] Add bounded custom profile curves with an explicit validated sampling contract: 2–17 normalized setback-coefficient samples, monotone endpoints, strict clockwise convex turns, schema migration, native editing, and shared SDK/CLI/MCP validation. Nonconvex profiles remain open; explicit open-surface modes are tracked below.
- [x] Basic loop cut through open quad strips and closed rings with numeric position and undo.
- [x] Expose vertex selection and component deletion through native UI, CLI/JSON-RPC command schemas, Python, and MCP.
- [x] Preview the selected seed's quad loop cut while changing numeric position, with Apply/Cancel and no live ID reservation.
- [x] Add loop-cut hover seed placement, click-to-choose, pre-commit pointer slide, click/Enter confirmation, transient previews, cancellation, native Save/undo guards, and all-profile pointer tests. See `docs/MODELING_LOOP_CUT.md`.
- [x] Add existing-edge slide and absolute loop-cut distance offsets with
  atomic validation, source-ID/attribute preservation, neighboring-loop rail
  orientation, native previews, and shared SDK/CLI/MCP commands. See
  `docs/MODELING_EDGE_SLIDE.md`.
- [x] Insert 1–64 evenly spaced loop cuts with a normalized group slide, native
  numeric preview/Apply/Cancel, source edge chains and face lineage, shared
  Python/CLI/MCP commands, dry-run, history, persistence, and replay.
- [x] Triangulate explicit source faces through shared commands and native previews, preserving corner UVs/normals/materials, deterministic fan diagonals, face lineage, undo/redo, persistence, and replay; see `docs/MODELING_TOPOLOGY.md`.
- [x] Fill complete selected planar boundary loops with convex ngons or deterministic concave/collinear triangulation, consistent winding, explicit cap material slots, new planar UV islands, preview/Save/Cancel, and atomic ambiguity/overlap errors; see `docs/MODELING_TOPOLOGY.md`.
- [x] Connect exactly two compatible boundary edges into one deterministic quad,
  preserving UV/corner-normal/material lineage with atomic rejection, undo,
  replay, and focused topology coverage. See `docs/MODELING_CONNECT.md`.
- [x] Connect explicit interior/boundary source-edge selections across faces
  containing two selected edges, with 1–64 segments, slide, seam/normal/material
  preservation, endpoint triangulation, topology lineage, native previews,
  Python/CLI/MCP access, and atomic history/persistence/replay. Faces with more
  than two selected edges reject; the command never grows the selected set.
  See `docs/MODELING_CONNECT.md`.
- [x] Add deterministic selected-triangle Quadrangulate with convex planar
  pairing, protected material/UV/normal seams, preserved fan interpolation,
  topology lineage, native guarded preview/Apply/Cancel/Save, and shared
  Python/CLI/MCP access. See `docs/MODELING_QUADRANGULATE.md`.
- [x] Add explicit boundary-to-boundary Knife chords on convex planar source
  faces, continuous visible-edge path picking, exact numeric endpoints,
  shared split points, corner/material preservation, guarded previews,
  Apply/Cancel/Save, history/replay, and Python/CLI/MCP access. See
  `docs/MODELING_KNIFE.md`.
- [x] Extend convex planar Knife cuts with shared internal intersections,
  deterministic child regions/subsegment selection, source-fan corner
  interpolation, boundary repair, atomic precision/budget rejection, and
  exact legacy noncrossing output. See `docs/MODELING_KNIFE.md`.
- [ ] Extend Knife to interior endpoints, concave faces,
  and projected cut-through; the broader Knife gate remains open.
- [x] Add surface-preserving edge and vertex dissolve with planar-region
  validation, compatible corner/material propagation, deterministic
  tessellation, shape-cage validation, native preview/Apply/Cancel/Save,
  history, replay, and shared Python/CLI/MCP commands. See
  `docs/MODELING_DISSOLVE.md`.
- [x] Bridge edge loops with twist, spans, and taper controls; see Section 6.1 and `docs/MODELING_BRIDGE.md`.
- [ ] Grid fill, non-planar hole filling, and general intersection-aware surface repair.
- [x] Live Boolean union, difference and intersection modifiers with editable
  operands, stack controls, Apply, dependency evaluation and atomic rejection
  within the documented runtime geometry contract. See `docs/MODELING_BOOLEAN.md`.
- [ ] Broaden general Boolean contact handling, latency and numerical robustness
  beyond the current explicit coplanar/tangent/empty/precision rejection limits.

### 6.2.1 Loop-cut implementation checklist

Evidence: `crates/ezee-core/tests/loop_cut.rs`, native picker/keymap tests, Python/MCP integration tests, and `artifacts/native-smoke-loop.png`. See `docs/MODELING_LOOP_CUT.md` for the precise contract.

- [x] Identify edges by object-local, canonical endpoint component IDs rather than array indices.
- [x] Expose a sorted edge inventory with incident face IDs through `mesh.edges`, Python, and MCP.
- [x] Add transactional edge selection; normalize reversed endpoint input and reject missing edges.
- [x] Traverse opposite edges in both directions from an interior seed and stop at mesh boundaries.
- [x] Support a closed quad ring without duplicating its closing vertex or edge.
- [x] Propagate the cut position across quads independently of endpoint ID order.
- [x] Insert one split vertex per crossed edge and two winding-preserving child quads per retired face.
- [x] Preserve untouched vertices, faces, and edge identities.
- [x] Return split-edge mappings, new connecting edges, face lineage, created IDs, and retired face IDs.
- [x] Reject non-quad paths, conflicting paths, invalid positions, exhausted allocators, and invalid output atomically.
- [x] Cover dry runs, undo/redo, branching ID watermarks, failed batches, stale edges, and save/reopen.
- [x] Save edge selections in schema 2 and migrate face-only schema 1 projects on open.
- [x] Provide edge mode, occlusion-aware edge picking, visible selection colors, and numeric cut position in the native UI.
- [x] Add edge-mode shortcuts for Max/Blender/Maya and an initial `Ctrl+R` loop-cut shortcut.
- [x] Exercise CLI, Python, MCP, and the native application against the same Rust command.
- [x] Add interactive hover preview and click-to-confirm/cancel behavior, sharing numeric one/multiple-cut parameters and the same validated Apply/Save path.
- [x] Add edge slide after insertion with a reversible numeric operation panel.
- [x] Add multiple evenly spaced cuts, signed object-local distance offsets,
  and boundary constraints.
- [x] Add the multiple-cut count, normalized slide portion, and signed
  object-local distance offset through `mesh.loop_cut_multiple` and
  `mesh.loop_cut_offset`; boundary violations reject atomically.
- [ ] Measure traversal, validation, and picking on representative large meshes; add caches where measured.
- [ ] Add an interaction recording and expert review for each input preset.

### 6.2.2 Bevel and modifier implementation checklist

Evidence: `crates/ezee-core/tests/bevel.rs`, `crates/ezee-core/tests/modifiers.rs`,
Python/MCP integration tests, and `docs/images/modifiers.png`. See
`docs/MODELING_BEVEL.md` and `docs/decisions/0003-modifier-evaluation.md` for the contract.

- [x] Offset each convex source face by a distance, bridge incident edges, and close vertex fans with consistent winding.
- [x] Preserve the editable source during modifier evaluation and extract a separate validated render mesh.
- [x] Return topology changes for destructive bevel and clear component selection when applying a stack prefix.
- [x] Reject boundary meshes, collapsed faces, unsupported segments/profiles, and invalid output atomically.
- [x] Add stable object-local modifier IDs and preserve allocation watermarks across undo branches.
- [x] Support enabled/mute, viewport visibility, render visibility, reorder, edit, remove, and explicit-target prefix apply.
- [x] Validate both viewport and render stacks before committing a source edit or modifier edit.
- [x] Expose source mesh, evaluated mesh, statistics, stack parameters, and dependency keys through Python and MCP.
- [x] Persist stacks and modifier allocation watermarks in schema 3; migrate schema 1/2 in memory.
- [x] Persist scene-linear emission/AO material channels in schema 4; migrate schemas 1–3 with documented defaults.
- [x] Add native modifier controls, source-cage component modes, and a repeatable bevel viewport capture.
- [x] Cover geometry scale sweeps, composed modeling fixtures, dry runs, history, failed batches, visibility, reopen, and stale modifier handling.
- [x] Add selected-edge bevel for disjoint convex interior edges with partial-neighborhood topology changes, face lineage, UV propagation, and atomic rollback.
- [x] Add selected-vertex bevel for convex closed-manifold corners, including adjacent selections, UV propagation, cap triangulation, and topology mappings.
- [x] Add connected selected-edge runs and complete corner miters from original source topology.
- [x] Add selected-edge/vertex modifier masks with explicit component IDs, native draft controls, Python/MCP schema exposure, schema 9 migration, target visibility, reorder/apply, rollback, save/reopen, and smoke coverage.
- [ ] Add richer miter diagnostics for concave or saddle neighborhoods.
- [x] Add rounded scalar segments/profiles for all-edge and selected-edge bevel paths.
- [x] Add bounded sampled profile curves with native editing and agent contracts; the optional `profile_curve` field is shared by destructive bevel, selected-edge bevel, and Bevel modifiers, with schema 17 persistence and migration. Explicit open-surface modes are tracked below.
- [ ] Add direct beveling of one-face boundary edges, with explicit control over the missing side of the profile. The [single-polygon rolled rim](docs/MODELING_BEVEL_BOUNDARY.md#roll-a-single-sheet-edge) supports either side and is headless-tested. Multi-face sheet borders and joined corners remain open; the [tested Solidify + masked Bevel workflow](docs/MODELING_BEVEL_BOUNDARY.md#a-rounded-rim-on-a-sheet-with-thickness) is available when a part should have thickness.
- [x] Add explicit boundary-corner beveling and open-surface interior-edge
  beveling under closed-only defaults, with schema migration, native previews,
  and shared agent contracts. These two bevel modes do not roll free edges; the separate rolled-rim tool extends a single sheet face. See
  `docs/decisions/0026-open-boundary-bevel.md`.
- [x] Add selectable miter types and local uniform overlap clamping, with
  metadata for the applied width and modifier/preview parity.
- [ ] Detect intersections between distant geometry and document a robust global overlap policy.
- [x] Benchmark dense meshes and add evaluated geometry/GPU caches using measured invalidation costs; the production viewport reuses per-object evaluated triangles and persistent vertex buffers across camera-only redraws, invalidating on displayed mesh, modifier, shape-key/frame, transform, material, selection, source-cage, visibility, and disposable-preview changes. See `docs/decisions/0020-viewport-geometry-cache.md`.

### 6.2.3 Modifier mask acceptance checklist

Evidence: `crates/ezee-core/tests/modifier_masks.rs`, native mask/save tests,
`python/tests/test_modifier_masks.py`, `examples/modifier-masks.json`,
`examples/modifier_masks_model.py`, and `docs/images/modifier-masks.png`.
Contract: `docs/decisions/0008-modifier-masks.md`.

- [x] Store explicit edge/vertex masks independently of live selection; both empty retains all-edge behavior.
- [x] Normalize command order and edge direction; reject mixed masks, duplicates, zero IDs, and stale active references atomically.
- [x] Reuse rounded edge and one-segment vertex kernels, preserve source geometry/selection/UV0, and expose evaluated geometry through both targets.
- [x] Resolve masks in their stack input; reject invalid source edits/reorders without silent remapping and preserve the suffix through prefix apply.
- [x] Expose native selection-to-mask creation, replace/switch/clear controls, mask counts, parameter bounds, draft reset, and draft-safe saving.
- [x] Expose optional mask fields in Rust/CLI/JSON-RPC/Python/MCP; verify generated MCP schema and real subprocess execution.
- [x] Persist masks in schema 9 and migrate schema 8 all-edge modifiers with empty masks without rewriting the original file.
- [x] Verify dry-run parity, invalid-mask rollback, visibility, history, apply, and save/reopen.
- [x] Produce and inspect a native GPU smoke capture and a deterministic CPU render of both mask types.
- [ ] Add automatic mask remapping through general topology-changing modifier stacks.
- [ ] Add mask authoring/preview on evaluated input geometry for later stack entries.

### 6.3 Modeling interaction quality

- [ ] Preview the result before commit whenever the operation can be expensive or destructive.
- [ ] Keep the operation panel visible while dragging and allow typed values at any time.
- [ ] Preserve selection and active element according to a documented rule.
- [ ] Report topology changes and component remapping to the command result.
- [ ] Add progress and cancellation for large meshes.
- [ ] Add reference screenshots and short videos for each tool in the manual.

### 6.4 Modeling acceptance fixtures

- [x] Cube-to-beveled-prop exercise with frozen command/checkpoint digests, native Preview/Apply/Cancel/history/Save coverage, and Python/CLI/MCP/replay/render parity. See `docs/MODELING_WORKFLOWS.md`.
- [x] Cylinder-to-hard-surface-handle exercise with frozen command/checkpoint digests, native Preview/Apply/Cancel/history/Save coverage, and Python/CLI/MCP/replay/render parity. See `docs/MODELING_WORKFLOWS.md`.
- [x] Plane-to-simple-chair exercise using fill, loop, component transforms, and region/individual extrude, with frozen command/checkpoint digests, native ComponentDraft/operation coverage, and Python/CLI/MCP/replay/render parity. See `docs/MODELING_WORKFLOWS.md`.
- [x] Extend the chair exercise with inset and bevel. The central seat is inset, raised, and rounded on its four top edges with an explicit three-segment bevel; the remaining legs, backrest, and rails retain their source geometry. See `docs/MODELING_CHAIR_INSET_BEVEL.md`.
- [x] Open and closed manifold fixtures. `examples/mesh-fixtures/open-box.json` and `closed-box.json` use the same eight vertices. Diagnostics verify the open boundary and the closed manifold via the release CLI and SDK.
- [x] Non-manifold and degenerate fixtures that produce understandable warnings. `python/tests/test_diagnostics.py` checks the reported cause, affected IDs, and suggested fix for a zero-area face, a three-face edge, and a disconnected vertex fan. These invalid inputs are reported as errors; an open boundary is a warning.
- [x] A scripted modeling benchmark produces the same final digest in native smoke, CLI, Python, MCP, save/reopen, and journal replay paths; 12 CPU render comparisons are pixel-identical. Native OS input remains open.
- [x] Round the twelve original convex outer edges after inset/recess without weakening source/final mesh validation. The exact five-command regression, 64 width/segment cases, cavity/UV/volume invariants, native previews/history/Save, and Python/CLI/MCP/replay/render paths are covered. All-edge concave cavity bevel remains open; see `docs/MODELING_BEVEL_AFTER_RECESS.md` and decision 0034.

---

## 7. Modifier and dependency system

### 7.1 Modifier contract

- [x] Define a typed modifier interface: input geometry, parameters, evaluated geometry, diagnostics, and dependency keys for the initial Bevel stack.
- [x] Add stable modifier IDs, display names, enabled/mute state, viewport/render toggles, and order.
- [x] Add modifier categories as the available set grows. The [Add Modifier catalog](docs/MODIFIER_WORKFLOW.md) groups all nine modifier types. The [taxonomy audit](tools/audit_modifier_categories.py) passed against all 14 live modifier commands with mandatory metadata, plus 17 self-test cases.
- [x] Support reordering and explicit apply/collapse with an undoable transaction.
- [x] Cache evaluated results and invalidate only affected branches. Target/frame/prefix-keyed session caches reuse matching earlier prefixes and replace changed branches; `crates/ezee-core/tests/evaluation_cache.rs` covers reuse, source edits, target separation, and persisted-cache exclusion.
- [ ] Report unsupported topology, self-intersection, and parameter errors without crashing the viewport.
- [ ] Make modifier parameters animatable through the same property system as transforms. The supported scalar/TRS and Step-only discrete subset is complete in Section 9.1.1; additional fields remain open.

### 7.2 Initial modifier set

- [x] Initial Bevel: bounded 1–16 segment all-edge/edge bevel with scalar profile and explicit edge/vertex masks on supported closed manifold source meshes. Advanced curve/miter controls remain in Section 6.2.2.
- [x] Mirror modifier with object-local axis, merge distance, clipping guard,
  positive-half bisect, viewport/render visibility, persistence, native
  inspector controls, CLI/JSON-RPC, Python, MCP, and atomic evaluation tests.
- [x] Array with linear offset, count, repeated object offset transform, visibility controls, persistence, native inspector, CLI/JSON-RPC, Python, MCP, and atomic evaluation tests.
- [x] Solidify with validated thickness/offset, boundary side closure, inner/outer winding, visibility controls, persistence, native inspector, CLI/JSON-RPC, Python, MCP, and atomic evaluation tests.
- [x] Subdivision surface with bounded Catmull-Clark levels, separate viewport/render settings, boundary rules, UV propagation, persistence, native inspector, CLI/JSON-RPC, Python, MCP, and smoke coverage.
- [x] Weighted Normal modifier with bounded strength, persisted corner normals,
  smooth CPU/GPU/glTF shading, visibility controls, and agent/native coverage.
- [x] Editable XForm modifier with TRS controls, inverse-transpose normals,
  stable topology/attributes, stack visibility/order/apply, schema migration,
  and shared native/agent coverage.
- [x] Boolean with explicit runtime geometry diagnostics, source-preserving
  evaluation and atomic unsupported-contact rejection. Formal certification
  remains separate; broader geometry robustness is tracked in Section 6.
- [ ] Decimate as an optional optimization modifier.
- [ ] Normal, smoothing, and material-index modifiers only after the core set is stable.

### 7.3 Modifier acceptance tests

- [x] Reordering modifiers persists the final stack order; invalid orders roll back, including render-only failures.
- [x] A modifier hidden in the viewport affects render-target geometry when enabled and visible for render; globally muted modifiers affect neither target. The CPU final renderer evaluates the render target; modifier/render tests and shared deterministic fixtures cover the result.
- [x] Editing a source mesh invalidates the minimum required cache while
  preserving only entries whose dependency keys still match.
- [x] Applying a stack prefix produces the same geometry as evaluating that prefix for the explicit target; the remaining stack is preserved and revalidated.
- [x] A dependency cycle is rejected with a useful path through the cycle. The [Boolean dependency check](docs/MODELING_BOOLEAN.md) reports the closed object-ID loop, omits any leading branch, and includes muted operands in validation.

---

## 8. Materials, lighting, and rendering

### 8.1 PBR material workflow

- [x] Define a material with base color, metallic, roughness, emission, and ambient occlusion fields and working viewport evaluation.
- [x] Extend the material with bounded rendered alpha/transmission, normal, and
  height behavior. AlphaMask/Opaque/Blend modes, straight-through transmission,
  CPU compositing, GPU alpha blending, native controls, and focused regressions
  are implemented, including base-color texture alpha in visibility and
  shadows; refraction remains open. Verification is tracked below.
- [x] Distinguish linear data from sRGB display color in the schema and UI.
- [ ] Support image textures, procedural values, UV coordinates, object coordinates, and basic transforms.
- [x] Support ordered material slots and transactional per-face assignments,
  with object-material fallback, topology propagation, native inspector controls,
  Python/MCP command coverage, and CPU/GPU/glTF material resolution.
- [x] Add a compact material inspector with shared material users, edit/copy/rename/delete/unassign controls, numeric values, and an sRGB picker.
- [x] Add project-relative PNG/JPEG base-color loading, bounded decode/sampling, texture previews, and missing-file diagnostics.
- [x] Add deterministic Studio, Three-Point, Product, and Overcast light
  presets that replace saved point lights/environment while preserving camera,
  output, and sampling settings. Expose the undoable command, native Render
  controls, sync/async Python, CLI/MCP, journals, and packaged examples. HDR
  images and image-based lighting remain open. See decision 0032.
- [x] Add import/export mapping for glTF scalar PBR materials, including
  multiple material primitives for authored face slots.

### 8.1.1 Material implementation checklist

Evidence: `crates/ezee-core/tests/materials.rs`, Python/MCP subprocess tests,
`examples/material_model.py`, and `docs/images/material-inspector.png`.

- [x] Validate finite colors, metal/roughness/AO ranges, and bounded nonnegative emission strength.
- [x] Read full material values and sorted object users through `scene.material` and `ezee_material`.
- [x] Replace/rename a material atomically and update all object users without dangling references.
- [x] Reject removal of assigned materials unless explicit unassignment is requested.
- [x] Provide create/edit/rename/assign/unassign/remove through the same Rust command schema in native UI, CLI, Python, and MCP.
- [x] Preserve edit history, dry-run behavior, revision guards, project reopen, and geometry dependency keys.
- [x] Migrate old materials to zero emission and full ambient occlusion in schema 4, then add schema 5 UV/texture defaults without rewriting older files on open.
- [x] Use scene-linear stored RGB, IEC sRGB conversion for picker colors, and documented display mapping.
- [x] Apply emission to outgoing surface color and AO to the ambient term in the GPU viewport.
- [x] Add project-relative base-color PNG/JPEG assets, bounded decoding, CPU/GPU sampling, and an inspectable asset report.
- [x] Add per-face-corner UV0 attributes and per-face material slots with
  topology propagation rules.
- [x] Add box-projection UV authoring, explicit UV set/clear commands, and inspectable agent methods.
- [x] Add a native UV0 editor with source/candidate preview, island transforms,
  independent face-local corners, bounded seam tools, connected-chart projection,
  and grid packing through guarded shared commands.
- [x] Add bounded conformal flattening of complete mapped disk charts with
  seam-wedge separation, sparse LSCM, deterministic pins, injectivity checks,
  native staged preview, and shared Python/CLI/MCP access. Closed/annular charts
  need seams; automatic seam inference and user pins remain open.
- [x] Add persisted UV0 and per-set seam tables, additional named UV sets,
  legacy schema compatibility, topology pruning, atomic set/clear/update, and
  direct named-set transforms. Focused named-UV coverage and native controls
  are recorded in the 2026-11-14 and 2026-11-21 slices.
- [ ] Complete broader curved-chart qualification, distortion optimization,
  advanced automatic packing, and richer per-set seam policies.
- [x] Add bounded selected-face planar UV projection with explicit mapped-face
  validation, dominant-axis selection, staged `mesh.uv_set` preview/Apply/
  Reset/Save, preservation of unselected UVs, and stale-source guards. Bounded
  seam tools, connected-chart unwrap, grid packing, persisted seam tables,
  and additional named UV sets are available below and in the later named-UV
  slices. The separate conformal command handles supported curved disk charts.
- [x] Add individual UV corner selection by face ID and corner index, stable
  overlap cycling, candidate-space pointer dragging, a keyboard-accessible
  handle list, active U/V coordinates, and selected-corner numeric deltas.
  Stage only touched faces through `mesh.uv_set`, preserve other corners and
  seams, and share Apply/Save/Reset, undo/replay, stale-source, and agent guards.
- [x] Add staged arbitrary-angle rotation for a canvas-selected UV island.
  The entered finite angle uses the island's deterministic UV bounds as its
  pivot and emits the existing guarded `mesh.uv_transform` command; the
  quarter-turn shortcut and preview/Apply/Save/undo lifecycle remain intact.
- [x] Add bounded explicit UV seam authoring for selected interior edges.
  Deterministically nudge the higher-ID incident face's endpoint UV corners
  through staged `mesh.uv_set`, preserving topology while feeding seam-safe
  island traversal; boundary, duplicate, unmapped, empty, and already-seam
  selections reject atomically. Persisted per-set seam tables, bounded seam
  clearing, and topology-aware unwrap are covered below and in the later
  named-UV slices.
- [x] Add bounded seam clearing for seams created by the explicit UV contract.
  It stages the exact inverse `mesh.uv_set` payload and rejects arbitrary
  hand-edited UV mismatches atomically. Arbitrary seam metadata and richer
  per-set seam policy remain open pending the broader UV schema slice.
- [x] Add deterministic core `Mesh::unwrap_uv0_islands(face_ids)` for mapped
  connected charts. Empty scope targets all mapped faces; explicit scope is
  stable and bounded; existing UV seams remain chart boundaries; each chart
  receives one dominant projection and stable spacing, with atomic rejection
  for duplicates, unknown/unmapped faces, and invalid output. Curved-surface
  flattening, distortion optimization, and advanced automatic packing remain
  open; bounded grid packing is delivered.
- [x] Expose deterministic connected-island unwrap in the native UV Layout
  draft. Selected faces use explicit mapped scope; with selection-only off the
  command uses default-all mapped scope. Preview, Apply, Reset, Save, stale
  guards, undo, and replay follow the existing atomic UV lifecycle.
- [x] Pack connected UV islands as intact units through `mesh.uv_pack_islands`
  and native Pack islands. Preserve one affine transform per chart, reject
  partial charts and seam-continuity changes, and provide sync/async Python,
  generated CLI/MCP access, guarded drafts, persistence, and replay.
- [x] Deliver explicit UV0 translation/rotation/signed scale/pivot with mapped
  face subsets, native staged controls and 2D source/candidate layout preview,
  atomic Save/history/agent guards, sync/async Python, CLI/MCP, and journal
  replay. Verify UV-to-texture orientation and sampled rendering across CPU,
  GPU, and glTF. See decision 0031.
- [x] Verify the portable UV demo from fresh extraction, including its texture,
  packaged SDK journal/render workflow, and native launcher.
- [x] Add a bounded shared base-color alpha-mask contract: Material-panel
  opacity, GPU discard, CPU ray-hit skipping, and shadow-cache filtering all
  use a `0.5` cutout threshold with focused CPU/GPU tests.
- [x] Add bounded Blend mode and straight-through transmission to the shared
  material contract. CPU compositing, shadow attenuation, GPU alpha blending,
  native Material controls, and focused CPU/GPU tests pass; refraction remains
  open.
- [x] Integrate base-color texture alpha for AlphaMask/Opaque/Blend visibility,
  factor/transmission behavior, textured shadows, reloads, and bounded GPU
  storage with fallback/recovery. Focused core tests pass **26/26** and real
  GPU renderer regressions pass **18/18** on RTX 3090 Ti/Vulkan.
- [x] Extend materials with linear tangent-space normal and grayscale height
  textures, bounded strengths, deterministic CPU tangent-frame shading, GPU
  preview perturbation, native Material-panel controls, malformed-input
  rejection, and focused CPU/GPU regressions. Height maps perturb shading only;
  geometry displacement remains open.

### 8.2 Viewport renderer

- [x] Implement solid and material-preview pipelines. The [GPU triangle check](docs/acceptance/RENDER_AND_VIEWPORT_20261209.md) verifies paint edits affect Material preview and leave Solid clay unchanged.
- [x] Add physically meaningful roughness/metallic response and environment lighting. [GPU pixel checks](docs/acceptance/RENDER_AND_VIEWPORT_20261209.md) cover two direct lights and the constant environment. Full HDR/reflection parity remains separate below.
- [x] Add selection outlines, wire overlays, face/corner normal visualization,
  and face-orientation diagnostics. Normals use session-only cached geometry,
  world-unit length, explicit depth/through-surface display, source/evaluated
  contexts, and visible truncation at the bounded display budget. GPU checks
  cover visibility, occlusion, transforms, cache recovery, and resource rebuild.
- [x] Add session-only Face orientation diagnostic fill with blue fronts/red
  backs from evaluated triangle winding, opaque depth despite material alpha
  and X-ray, selection/source-cage overlays, keyboard-accessible controls,
  and GPU checks for camera reversal, mirrored previews, and evaluated Mirror.
- [x] Keep implemented viewport material parameters in the shared scene representation used by native and headless clients.
- [x] Reuse supported scalar/base-color/UV/emission/AO parameters in the offline renderer; the native preview consumes saved point-light/environment settings and presents the exact CPU render artifact for side-by-side review. Path-traced reflections and full environment parity remain open.
- [x] Match unoccluded multi-light direct shading through all 32 saved point
  lights, GGX/Smith and two-sided normals; verify real GPU pixels for
  add/remove/reorder, the last light, and dielectric/metal roughness cases.
- [x] Add cached BVH point-light visibility shadows to the material preview;
  compare occluded multi-light fixtures, hidden/distant blockers, animation,
  pending geometry and capability fallback with final renders.
- [ ] Add full GPU environment/IBL parity and path-traced reflection agreement.
  The viewport now has a bounded constant-environment IBL approximation with
  metallic-aware diffuse energy, Fresnel-tinted specular response, and a
  roughness fade; HDR environment maps and exact CPU reflection agreement
  remain open.
- [x] Add a deterministic viewport GPU resource-reset contract: idempotent
  rebuild requests recreate viewport pipelines, targets, caches, uniforms,
  shadows, and the registered egui texture; rendered-preview workers are
  cancelled and stale pixels cannot publish across resource epochs. Add the
  `Viewport::replace_render_state` hand-off so a host-created replacement
  `egui_wgpu::RenderState` rebuilds the same resources after permanent device
  loss while preserving scene/session state; adapter creation and surface
  ownership remain host-owned.

### 8.3 Offline ray tracer

- [x] Define camera, sampling, bounce, output, and color-management settings; shutter/denoise remain open.
- [x] Implement triangles, transforms, scalar/base-color/normal/height texture
  materials, point lights, environment, and limited reflection; instancing,
  and area lights remain open.
- [x] Add deterministic thin-lens depth of field with scene-unit aperture
  radius, axial focus distance, exact zero-aperture pinhole compatibility,
  saved camera settings, native controls, CPU rendered previews, and actual
  camera metadata. Raster Solid/Material previews remain pinhole.
- [x] Add cancellation/progress hooks and atomic output; progressive resume remains open.
- [x] Add deterministic seeds and a small test scene suite.
- [x] Add PNG and scene-linear RGB float32 OpenEXR output; multilayer/AOV output remains open.
- [x] Document which viewport features are preview-only and which are final-render accurate.

### Render acceptance gate

- [x] A saved scene renders headlessly with no UI.
- [x] A material preview and final render agree on the major material response for the supported scalar/base-color/UV/emission/AO subset; GPU light/environment inputs are sourced from saved render settings and a native smoke capture presents the CPU artifact.
- [x] A deterministic fixture produces a stable pixel digest across repeated runs.
- [x] A render can be requested by CLI, Python, MCP, or the native toolbar/panel and returns a PNG artifact plus metadata.

---

## 9. Animation and deformation

### 9.1 Timeline and keyframes

- [x] Timeline current-frame control, previous/next frame buttons, and transform key insertion.
- [x] Keyframe insertion, replacement, deletion, and sorted deterministic sampling through the command API.
- [x] Linear and stepped interpolation for translation, Euler rotation, scale, and shape-key weights; Bezier handles remain open.
- [x] Persist an editable playback range and frame rate, validate the range, and expose it to the native timeline, CLI, Python SDK, JSON-RPC, and MCP.
- [x] Transform tracks with local object-space values and sampled location, rotation, and scale channels.
- [x] Native current-frame pose editing with an explicit session-local Auto-key policy for gizmos and numeric transform drafts; off edits the base pose, on creates/replaces one current-frame key while preserving interpolation.
- [x] Compact keyframe editor with object/property filters, exact key selection,
  transform and shape-weight markers, retiming, interpolation, deletion, and
  atomic Save/undo integration. Full dope-sheet editing and animation clips
  remain open.
- [x] Duplicate a committed transform, shape-weight, or typed property key to
  an explicit empty frame. Preserve value/interpolation/source, preview the
  destination without changing the saved frame/range, reject collisions and
  stale sources, and retain Apply/Cancel/Save plus one-step undo/redo. See
  `docs/ANIMATION_KEYFRAMES.md`.
- [ ] Animation actions/clips that can be named, duplicated, and assigned.
- [x] Add multi-key marker/exact-list selection and signed frame-offset
  retiming across transform/shape/property tracks. Preview all shifted tracks
  at the first destination, preserve authored values/interpolation, allow
  selected-source overlap, reject collisions/float collapse/stale sources,
  and commit atomic Apply/Save with one-step undo/redo. Full dope-sheet editing
  remains open; see `docs/ANIMATION_KEYFRAMES.md`.
- [x] Scale selected key times around an explicit pivot, including compression,
  expansion, and reversal. Preserve stationary pivot keys, values and
  interpolation; reject float collapse, unselected collisions, stale sources,
  and unsafe close-key removal. Share preview/Apply/Cancel/Save and one-step
  history with offset retiming. See `docs/ANIMATION_KEYFRAMES.md`.
- [x] Add box selection of visible timeline marker centers and pointer drag
  retiming across typed tracks. Preserve hidden selections, stage release
  before Apply/Save, preview without source edits, cancel stale/focus/layout
  changes, and protect history and collisions. Exact-key and numeric controls
  provide a keyboard alternative; native OS-input acceptance remains open.
- [x] Property-level keying for supported modifier and shared-material values, with typed targets and native/agent access; see Section 9.1.1 for the bounded field list and validation evidence.

### 9.1.1 Typed modifier and material property tracks

Evidence and boundaries: `docs/PROPERTY_ANIMATION.md`, decision 0029,
core/Python/native property-animation tests, and the reference-scene verifier.

- [x] Persist typed modifier/material property targets and sorted keys in schema
  20; migrate schemas 1–20 in memory without rewriting files on open.
- [x] Expose set, sampled insert, remove-key, and clear-track commands through
  Rust, CLI, JSON-RPC, sync/async Python handles, generated contracts, and MCP.
- [x] Animate supported Bevel/Mirror/Solidify/Weighted Normal scalars and XForm
  TRS channels with Linear/Step sampling while retaining authored bases.
- [x] Animate supported Bevel/Array/Subdivision integer values and the Bevel
  overlap-clamp boolean with Step-only validation and no implicit rounding.
- [x] Animate shared PBR RGB and scalar factors for all object/face-slot users;
  preserve base-color alpha, texture references, and authored material values.
- [x] Sample geometry/materials at the requested frame in CPU rendering and
  native GPU preview; invalidate caches from evaluated property dependencies.
- [x] Provide native property-target/value/key/clear controls and compact
  timeline editing, retiming, interpolation, deletion, and draft Save guards.
- [x] Keep tracks attached to stable modifier IDs during reorder, retarget
  material renames, clean deleted targets, and preserve compatible copy data.
- [x] Reject Apply of animated modifier prefixes until their tracks are
  explicitly cleared; retain property animation through object Freeze/Reset.
- [x] Preserve native editable tracks in Save/reopen and journal replay; glTF
  samples supported values and reports tracks it cannot export.
- [x] Verify Linear/Step samples before, between, and after keys against
  independently authored static geometry and CPU renders.
- [x] Deliver a portable Windows demo with endpoint renders, native smoke,
  checksum, manifest, and fresh-extraction Python/native verification.

### 9.2 Deformations

- [x] Shape keys/morph targets with a basis, named targets, object-local vertex positions, weights, and command authoring.
- [x] Animated shape-key weights with deterministic linear sampling.
- [x] Native named-target authoring with isolated full-strength cage display,
  vertex/edge/face Move/Rotate/Scale, Linear/Step keyed weights, preview/atomic
  Save, undo/redo, and guarded live-agent writes. The shared
  `animation.transform_shape_key` command preserves the basis, other targets,
  weights, UVs, modifiers, and selection. See `docs/HUMAN_QUICKSTART.md`.
- [x] Modifier evaluation order is explicit: shape keys evaluate on the source mesh before the modifier stack; transform animation evaluates in object space at the scene frame.
- [x] Basic Simple Deform modifier after reliable shape keys: editable Bend,
  Twist, and Taper with explicit local X/Y/Z axes, Origin, and reference Length.
- [x] Preserve the source cage, IDs, topology, UVs, material assignments, and
  shape targets; transform authored corner normals with the local Jacobian.
- [x] Native settings use staged edits, Reset, Update, atomic Save, undo/redo,
  and guarded live-agent writes; stack visibility, order, apply/remove work.
- [x] Animate angle/factor through typed Linear/Step property tracks in native,
  Python sync/async, CLI/JSON-RPC/MCP, journals, and CPU/GPU evaluation.
- [x] Reject singular/inverted/nonfinite results without relaxing evaluated
  polygon validation; document segmentation and global intersection limits.
- [x] Persist in schema 21 and bake sampled glTF geometry with an explicit
  nonlinear morph-preservation fallback. See `docs/SIMPLE_DEFORM.md`.
- [x] Verify all modes/axes, independent geometry/normal invariants, GPU/static
  samples, native lifecycle smoke, and fresh portable extraction with packaged
  Python replay/render and native launcher verification.
- [ ] Lattice, limits/falloff, deformation gizmos, and generated tessellation.
- [x] Export a minimal animated glTF fixture where supported; transform tracks use
  glTF LINEAR/STEP channels and the exporter reports mixed-interpolation limits.
- [x] Export compatible named shape targets, current weights, POSITION/NORMAL
  deltas, and LINEAR/STEP weight animation alongside transform channels; retain
  UV/material splits and bake compatible linear modifier geometry into each
  target. Unsupported geometry/target combinations bake with warnings; mixed
  weight interpolation keeps current weights without animation. Morph import
  remains open. See `docs/INTERCHANGE.md`.

### 9.3 Animation acceptance tests

- [x] A cube changes position, rotation, and scale over a known frame range.
- [x] A mesh changes shape through a named shape key and returns to the basis at weight zero.
- [x] Scrubbing, saving, reopening, and headless evaluation agree on frame results.
- [x] A single animated frame can be rendered deterministically; core rendering exposes progress/cancellation hooks, with transport-level job controls still open.
- [x] Render an inclusive frame range to numbered PNG artifacts from CLI, Python, JSON-RPC, and MCP while streaming one frame at a time.
- [x] Verify frame-range output with deterministic digests, completed-frame metadata, overwrite protection, and an end-to-end Python integration test.
- [x] Verify native Auto-key routing, exact-frame sampling, base-pose preservation, interpolation preservation, and a GPU smoke capture of the evaluated pose.

---

## 10. Command system, undo, and reproducibility

### 10.1 Command registry

- [x] Define the 93 shipped scene commands once with stable names, version-1 metadata, argument types, result variants, context, and documentation paths; generate self-contained input/envelope/output schemas and discover them through CLI, Python, JSON-RPC, and MCP.
- [x] Generate a typed Python method for every shipped scene command and a reference page from the built Rust registry; CI rejects stale generated output.
- [x] Expose one versioned public registry inventory for scene commands and native editor actions through Rust protocol, CLI, Python, MCP, and a generated reference page; native action execution remains editor-only.
- [x] Execute the catalog's native actions through the authenticated live-editor bridge with project/revision guards, UI-busy protection, Python/async wrappers, and the MCP `ezee_action` tool.
- [ ] Define every user-visible action once in a command registry.
- [ ] Give each command a stable name, version, input schema, output schema, permissions/context, and documentation URL/path.
- [ ] Generate action search entries, keymap entries, CLI help, Python wrappers, and MCP tool definitions from the registry where practical.
- [x] Validate arguments before changing the scene. Typed command parsing and candidate-scene batch validation precede commit; per-command invalid-input and failed-batch tests verify unchanged content, selection, revision, history, and ID allocation.
- [ ] Support `dry_run` to return validation, affected IDs, estimated cost, and warnings.
- [ ] Return changed IDs, new revision, warnings, and artifact paths after execution.

### 10.2 Transactions and undo

- [x] Group native object transform drags into one logical undo step; Escape cancels the preview.
- [ ] Support begin, commit, rollback, and nested transaction semantics.
- [ ] Store enough information for undo without requiring a full scene copy for every keystroke.
- [x] Make undo/redo available to UI, JSON-RPC stdio, Python, and MCP, including shared history through the live-editor bridge.
- [x] Document that undo/redo and the command journal belong to one session; `.ezee` reopen resets both. Standalone CLI `run` sessions do not share undo state; exported journals reconstruct history during replay.
- [x] Expose a versioned command log that can be copied, saved, and replayed. The journal embeds an exact base snapshot, command batches, undo/redo events, origin/action metadata, revision/content/state digests, and final verification; CLI replay reconstructs a new project and protocol/Python/MCP replay requires the exact fresh base session.
- [x] Ensure a failed command leaves the scene and selection unchanged.

### 10.3 Determinism

- [x] Define random-seed handling for deterministic rendering; procedural operation seeds remain open.
- [x] Avoid dependence on object enumeration order where results are meant to be deterministic.
- [x] Add scene digest and command-log replay tests, including malformed journals, stale/base mismatches, dry-run atomicity, undo/redo branches, allocation watermarks, bounded history, and atomic export.
- [x] Record application version, schema version, platform, renderer identity, seed,
  frame, image digest, triangle count, and asset diagnostics in every generated
  still or frame-range render artifact.

---

## 11. Python, CLI, and agent access

### 11.1 CLI

- [x] Create `ezee` commands for `new`, `inspect`, `run`, `render`, `render-range`, `validate`, and `serve`; `open` and `convert` remain open.
- [x] Support a script file and stdin for non-interactive command execution. `ezee run <project> <commands.json|->` accepts a command array atomically; CI uses script files and Python bridge/bevel/component integration tests exercise stdin. Journal replay accepts files/stdin separately.
- [ ] Provide human-readable output and `--json` output with the same result information.
- [x] Return non-zero exit codes for validation errors, missing assets, render failures, and unsupported schema versions.
- [x] Add examples for creating a scene, modeling a box, applying modifiers, assigning materials, texturing, and rendering.
- [x] Add an explicit live-editor example that connects through the descriptor, edits the shared document, prints its digest, and saves on request.

### 11.2 Python SDK

- [x] Provide a typed Python package with stable names and generated reference documentation for scene commands and native editor actions.
- [x] Expose connection, scene inspection, transactions, queries, modeling, component deletion, modifiers, materials, still/range render, animation settings, transform-keyframe, and shape-key commands.
- [x] Make Python objects lightweight handles around stable IDs rather than hidden copies of scene data. `ObjectHandle`, `ModifierHandle`, and source `ComponentHandle` are integer/JSON-compatible, read scene data on demand, and route edits through the existing guarded command path; async clients expose awaitable object handles.
- [x] Return generated typed result data for scene commands and structured native-action results with revision/digest metadata; synchronous and asynchronous object/modifier handles now layer on top without copying scene data.
- [x] Support async render progress, explicit cancellation, and opt-in push
  notifications through the Python SDK; general long-operation job handles
  remain open.
- [x] Run local Python scripts against either a running UI (`Client(bridge=...)`) or a headless session (`Client(binary=..., project=...)`).
- [x] Add a general asynchronous Python client with explicit job handles, progress,
  cancellation, and reconnect policy. `python/ezee/async_client.py` wraps the
  existing transport without duplicating command semantics; ordinary SDK and
  generated-command helpers are awaitable, render jobs expose `status`/`wait`/
  `cancel`/`events`, and reconnect/session replacement is explicit so timed-out
  writes are never retried implicitly. Focused real-process coverage lives in
  `python/tests/test_async_client.py`.

Supported connection API (typed generated commands and sync/async ID handles are also implemented):

```python
from ezee import Client

with Client(bridge="G:/DEV/EZEE_3D/artifacts/ezee-agent.json") as app:
    app.inspect()
    handle = app.create_cube("Handle", 2.0)
    cap = app.inset(handle, [10], 0.08)
    app.extrude(handle, cap, 0.40)
    app.add_bevel(handle, width=0.02)
    app.save("G:/DEV/EZEE_3D/artifacts/handle.ezee")
    app.render(path="G:/DEV/EZEE_3D/artifacts/preview.png", frame=1)
```

For a headless session, replace `bridge=...` with `binary=...`; do not combine
them. Explicit JSON command batches use `app.batch([...])` for one atomic undo
step. Each high-level helper call above is otherwise its own transaction.

### 11.3 MCP/agent adapter

- [x] Define a local MCP server that maps MCP tools to the command registry.
- [ ] Include tool descriptions with units, selection semantics, side effects, examples, and failure cases.
- [x] Provide read tools before write tools: scene summary, object tree, selection, mesh statistics, modifier stack, materials, asset diagnostics, render metadata, and frame-aware evaluation.
- [x] Provide write tools for supported cube/modeling/component-deletion/modifier/material/UV/still-render/frame-range/project/animation operations.
- [x] Require explicit scene/project IDs and revision expectations for writes.
- [x] Support `dry_run` for atomic command batches without reserving predicted IDs.
- [x] Add deterministic transaction IDs, changed object IDs, and warning slots to
  command results; asynchronous render jobs now expose UUIDs, cancellation, and
  progress/result polling through stdio, the live bridge, Python, and MCP.
- [x] Stream opt-in `render.job.progress` notifications for long-lived stdio
  JSON-RPC and authenticated native-bridge clients, with coalescing, terminal
  delivery, Python `render_subscribe`/`poll_events` helpers, and polling
  compatibility. MCP keeps its portable polling contract until host-side
  notification support is standardized.
- [x] Add opt-in inline PNG images to MCP `ezee_render`, retaining Rust-backed structured metadata and the saved artifact; cap image bytes and preserve render success when a preview is omitted. See `docs/MCP_VISUAL_REVIEW.md`.
- [x] Extend compact summaries and wireframe snapshots through `scene.summary`/`scene.snapshot`, CLI, sync/async Python, MCP, and the native bridge. Global object/vertex/edge budgets report omissions; complete filtered bounds/counts and explicit source/evaluated ID spaces support deterministic review. Reads preserve committed state/history during native drafts/dialogs. See `docs/AGENT_SNAPSHOTS.md` and focused core/CLI/MCP/native tests.
- [ ] Add safeguards for destructive operations: report affected counts and require an explicit confirmation flag when policy demands it.
- [x] Provide command-log export so an agent can explain and reproduce what it did through `command.log`, `command.log.save`, `command.log.replay`, Python `command_log()`/`save_command_log()`/`replay_command_log()`, MCP journal tools, and CLI replay.
- [ ] Test with Codex-style and Claude Code-style workflows using only the documented tools.

### 11.4 Agent quality targets

- [x] An agent can discover the scene without receiving the whole project file.
- [x] An agent can query an object by stable ID and receive geometry/material/modifier summaries through `scene.object`/`ezee_object`.
- [x] An agent can recover from stale IDs, validation errors, missing assets, and renderer cancellation/failures.
- [x] An agent can verify its result through a scene digest, mesh statistics, asset diagnostics, and a rendered preview.
- [x] An agent can request a deterministic numbered frame range through Python, JSON-RPC, or MCP and inspect per-frame metadata.
- [x] An agent can select and delete vertices, edges, or faces while receiving removed-component mappings and preserving atomic rollback.
- [x] Keep current MCP tool descriptions under 700 characters each and 10,000 total; detailed restrictions remain discoverable by command name. Full typed schemas remain available. See `docs/MCP_VISUAL_REVIEW.md` and `python/tests/test_mcp_preview.py`.

### 11.5 Live native-editor bridge

Evidence: `docs/decisions/0009-live-editor-agent-bridge.md`, the Rust bridge tests,
and `python/tests/test_live_editor.py` with `EZEE_NATIVE_TESTS=1`.

Transport and ownership:

- [x] Require explicit editor startup with `--agent-bridge <descriptor.json>`; never scan for or attach to an editor implicitly.
- [x] Bind only `127.0.0.1` on a random port and require a fresh session token before accepting JSON-RPC calls.
- [x] Publish a complete descriptor without overwriting an existing file; include protocol, schema, host, port, token, and editor PID.
- [x] Remove the matching descriptor on clean exit; document stale-descriptor recovery after a crash.
- [x] Keep the live `Scene` owned by the UI thread and service queued requests through the shared core protocol.
- [x] Bound the transport to eight clients, 16 queued calls, and 8 MiB per request; reject a full queue with `editor_busy`.
- [x] Expose connected-client count in the toolbar and dirty/draft/dialog/path/render-job state in discovery/inspection.

Human/agent coexistence:

- [x] Share project UUID, revision, stable IDs, component selection, modifiers, materials, animation, and undo/redo history.
- [x] Reject stale writes after another Python/MCP client or the human changes the document.
- [x] Reject committed writes, undo/redo, save, and open while UI drafts or document dialogs are pending; preserve reads and dry runs.
- [x] Reject `project.open` while the native document is dirty instead of silently discarding unsaved work.
- [x] Update native drafts and saved-document path/baseline after successful agent commits, save, or open.
- [x] Render stills/ranges from committed snapshots on workers, cap concurrency at two, and return the snapshot project UUID/revision.
- [x] Disconnect an attached Python/MCP client without closing its native editor.
- [x] Keep the default SDK/MCP mode as a separate owned headless document.

Acceptance and follow-up:

- [x] Start the actual GPU editor, connect two Python clients and MCP, and observe one shared scene digest.
- [x] Exercise shared undo/redo, stale-write rejection, masked Bevel edits, dirty-open protection, save/reopen, and descriptor cleanup.
- [x] Verify a snapshot PNG and native viewport capture from the agent-edited document.
- [x] Document both connection modes, absolute-path conventions, token handling, timeout recovery, and smoke-test setup.
- [x] Automate one exact native human pointer/keyboard edit interleaved with agent calls, including a real pending-draft `ui_busy` rejection, stale revision recovery, undo/redo, and journal replay. Three-profile equivalence and broader input acceptance remain separate gates; see `docs/acceptance/V15_AGENT_PARITY_PREP.md`.
- [x] Add live job progress, explicit cancellation, job IDs, and defined
  shutdown behavior for long-running renders. Polling and opt-in push progress
  now share the same retained job state; bridge clients are disconnected
  without mutating the native editor.
- [x] Export/replay the shared command log with originating client/action and revision metadata; native, JSON-RPC, Python, MCP, undo, and redo events are journaled and replay verifies visible plus allocation state.
- [x] Generate scene-command result schemas, Python wrappers, CLI discovery, and MCP registry discovery from one Rust declaration.
- [x] Publish MCP `outputSchema` contracts for typed command execution, undo/redo, document save/open, command-log reads, and asynchronous render-job tools; contracts are copied from the Rust protocol schemas at server startup and exercised against the live subprocess.
- [x] Publish Rust-backed MCP `outputSchema` contracts for inspection, selection sets, objects, edges, materials, evaluation, assets, render metadata/frame ranges, interchange reports, and command-log writes; live subprocess tests validate representative structured payloads.
- [ ] Generate the full action/command registry, result schemas, Python wrappers, CLI help, and MCP contracts from one definition. Scene and native-action registries now generate Python wrappers and the `ezee_action` MCP contract; complete command-tool generation remains open.
- [x] Add general async SDK support and explicit reconnect/session-replacement behavior; see the Python SDK contract and focused async integration tests above.
- [ ] Consider remote/network transport only after a concrete workflow needs it; define authentication and access policy before exposing it.

---

## 12. Interchange and asset pipeline

- [x] Export a self-contained glTF 2.0 JSON subset with evaluated meshes,
  transforms, scalar PBR factors, camera, point lights, UV0, and transform
  animation and compatible morph targets/weight tracks through CLI, JSON-RPC,
  Python, and MCP. Editable additive POSITION morph import is complete as
  recorded above; full material and morph-normal round-tripping remain open.
- [x] Import glTF 2.0 meshes, transforms, scalar PBR materials, cameras, point lights, and basic animation through CLI, JSON-RPC, Python, MCP, and the shared command engine. See `docs/INTERCHANGE.md` for the supported subset and limits.
- [x] Import GLB v2 containers through the same APIs, including embedded BIN/images, strict framing/padding/bounds validation, native routing, and source-independent history/replay.
- [x] Export the supported interchange subset as GLB v2, including embedded
  geometry/images, supported PBR/animation, and HDR emissive strength. See the
  verified GLB/EXR/vertex-snap milestone and its release-gate report above.
- [x] Embed project-relative PNG/JPEG base-color textures in self-contained glTF
  exports, with deterministic PNG conversion, deduplication, color/UV convention
  preservation, material-slot grouping, and explicit missing/unsupported warnings.
- [x] Import supported glTF PNG/JPEG base-color images into content-addressed payloads introduced in schema 15 and retained in current schema 21, preserving unsaved rendering, Save As portability, atomic transactions, undo, journal replay, and project packs. Unsupported UV/sampler/image features give explicit factor-only warnings; see `docs/INTERCHANGE.md`.
- [x] Import OBJ as a convenience format with clear limitations through native Import, CLI, JSON-RPC, Python, and MCP; supported OBJ/MTL data, validation limits, warnings, and rejected features are documented in `docs/INTERCHANGE.md`.
- [x] Add explicit OBJ meters-per-source-unit and X/Y/Z up-axis controls,
  proper rotation/scale, referenced bounds reports, native/CLI/Python/async/
  JSON-RPC/MCP access, exact default parity and source-independent replay.
  Unit/axis guessing and broader format support remain open.
- [ ] Preserve native features when round-tripping through the native project format.
- [ ] Add texture search paths, project-relative paths, and a missing-asset report.
- [x] Add pack/unpack project assets for portable handoff. The standard-library
  `python -m ezee.project` helper emits a checksummed `.ezee-pack` containing
  the native project and referenced textures, validates the manifest and
  project identity on extraction, rejects traversal/tampering, and stages
  extraction before writing the destination. See `docs/PROJECT_PACKAGING.md`.
- [ ] Add unit conversion on import/export with a visible summary of changes.
- [ ] Add triangulation and normal policy controls for formats that require them.
- [x] Add a sample asset library with licensed, redistributable fixtures. `assets/samples/` includes two original MIT-licensed editable projects, their generator, provenance and renders. Both were reopened and rendered with the release CLI.

---

## 13. Reliability, testing, and performance

### 13.1 Correctness

- [x] Unit tests for math, IDs, schema validation, serialization, and command validation. Core source tests, `tests/workflows.rs`, per-feature migration/validation tests, and registry schema tests cover the shipped subset; property-based/fuzz and universal edge-case coverage remain separate open requirements.
- [ ] Property-based tests for mesh invariants after extrude, inset, bevel, loop cut, weld, delete, and boolean operations. V11 retains five bounded generated tests (1,116 successful edits / 48 rollback cases). V12 adds three seeded mixed-edit/replay tests with 288 edit attempts, 72 allocator-exhaustion rollbacks, and 48 failed batches; independent incidence/winding/vertex-fan/Euler/volume, attribute, lineage, allocator, journal, and history checks cover the shipped subset. Boolean coverage and sustained fuzzing remain open; see the central V12 progress record.
- [ ] Fuzz malformed project files, command payloads, and topology inputs.
- [ ] Regression fixture for every fixed crash, data-loss bug, and incorrect modifier result.
- [ ] Test cancellation and failure rollback for every long-running operation.

### 13.2 UI and workflow

- [ ] Automate startup, preset selection, primitive creation, component edit, modifier edit, keyframe, save, reopen, and render. V14 has scripted native/package smoke and synthetic control regressions; V15's keyboard retry plan remains blocked before input, with no semantic workflow observation. See [V15 status](docs/acceptance/V15_STATUS.md).
- [ ] Run the same ten-minute modeling exercise with Max, Blender, and Maya presets. The V15 manifest defines the three rows; no expert completion result is recorded.
- [ ] Measure time-to-first-primitive, time-to-first-edit, and time-to-first-render for new users.
- [ ] Conduct expert review with at least one experienced Max, Maya, and Blender user.

### 13.3 Performance budgets

Set initial targets, measure on a documented reference machine, and revise only with evidence.

- [ ] Startup to interactive empty scene: target under 2 seconds after warm cache.
- [ ] Viewport interaction: target 60 FPS for a 100k-triangle visible scene on the reference machine.
- [ ] Common edit on a 100k-vertex mesh: target under 100 ms where preview is expected to be interactive.
- [x] Scene inspection response: target under 200 ms for ordinary scenes. The [reference benchmark](benchmarks/README.md#full-scene-inspection) measured 360 full `scene.inspect` round trips on five artist scenes and a 12-object assembly; all remained under budget (worst 97.08 ms).
- [ ] Project save: show progress and keep the UI responsive for large projects.
- [x] Render startup: show camera, sample, and progress metadata before the first tile completes. The [zero-row native and agent checks](docs/acceptance/RENDER_AND_VIEWPORT_20261209.md) cover the panel and queued job receipt.

The verified V14 release comparison records a committed component-transform
median of **145.1838 ms** on one sparse/reversed 103,041-vertex /
204,800-triangle mesh, compared with **349.2560 ms** for its matched baseline.
The descriptive reduction is **58.4305%** and all recorded topology, selection,
digest, undo, and save/reopen preservation checks pass. This does not meet the
100 ms target, measure native preview/input latency, or establish other common
edits. V15 performance work must retain exact build/fixture identity and fresh
preservation evidence; it is not promoted to a release result here.

The historical final V12 native-v2 reports measure pristine-empty startup **795.7039 ms**
and default-cube startup **803.7071 ms** (one sample each). The default report
records dense cold **911.7150 ms** (one sample); three-sample medians are warm
**32.0132 ms**, scripted orbit **30.8326 ms**, numeric object preview **253.3914
ms**, Apply **810.8270 ms**, Save **996.3381 ms**, and small render **34.9010
ms**. All five preservation checks pass; save/reopen parity is outside the
Save timer. The ordinary-release component median is **343.2042 ms**, so the
committed 100 ms target stays open. Scripted calls exclude OS-input delivery,
presentation, reader acceptance, and cache qualification; interactive startup,
FPS, save responsiveness, and render-startup metadata gates remain open. See
the central V12 progress record for exact hashes, fixtures, and raw reports.
V11b and earlier native reports retain their historical identities.

The v10/v9/v8/v7b records remain historical comparisons. The v10 headless comparison
preserves the normalized contract hash; its three-sample wall-clock ratios are
descriptive and do not establish an acceptance pass or save speedup.

The historical v6 source-state evidence measures one 103,041-vertex mesh
directly. `artifacts/single-dense-mesh-transform-opt-20261029.json` records a
committed component-transform median of **1,082.56 ms**, with candidate apply
220.22 ms, validation 198.41 ms, post-content digest 456.65 ms, and undo
512.11 ms. The 100 ms common-edit target remains open. Headless v6 medians
are 180.444 ms source summary, 413.073 ms viewport summary, 201.466 ms bounded
snapshot, 1,114.472 ms Bevel add, 728.174 ms save, and 36.875 ms render
startup/completion. `artifacts/alpha-performance-after-v6-20261029.json` and
`artifacts/alpha-performance-comparison-v6-20261029.json` retain equal contracts;
see `docs/PERFORMANCE.md` for samples, prior baselines, and measurement limits.

### 13.4 Safety and recovery

- [x] Autosave after configurable intervals and before risky destructive operations.
- [x] Recovery on next launch after an unclean exit.
- [x] Never overwrite the only copy of a project without a recoverable backup.
- [x] Redact secrets and local paths from optional diagnostics. The [opt-in support summary](docs/SUPPORT_POLICY.md) exports only fixed error/status labels, numeric counts and the CLI binary fingerprint. The real subprocess and unknown-field tests check missing assets, private names/paths and parser errors. Raw local logs and user attachments are not sanitized.
- [x] Add a safe mode that disables third-party extensions and loads the default keymap. [Safe mode](docs/SAFE_MODE.md) ignores persisted preferences, keymaps and layouts without rewriting them, uses the shipped 3ds Max preset, and refuses the agent bridge. There is no in-process third-party extension loader. Focused startup-policy and recovery tests passed on source.

---

## 14. Documentation and learning path

- [x] Getting started: install, choose a preset, navigate, create a primitive, save, and render. `README.md`, `docs/HUMAN_QUICKSTART.md`, and the packaged `TEST_THIS_BUILD.md` cover the portable/source paths and controls; fresh package verification checks the launchers and samples.
- [x] Max-to-EZEE, Maya-to-EZEE, and Blender-to-EZEE quick-reference pages. `docs/MAX_TO_EZEE.md`, `docs/MAYA_TO_EZEE.md`, and `docs/BLENDER_TO_EZEE.md` describe the actual shipped profile bindings, modeling translation, save/render path, agent path, and known limits.
- [x] Modeling guide covering the core tools with identical mouse/keyboard and command examples. [Four-tool cube](docs/MODELING_BASICS.md) pairs component picks and preset shortcuts with the same seven-command recipe; all four post-edit SDK digests match the archived native session.
- [x] Modifier, material, animation, render, project, and troubleshooting guides. The [model-to-render walkthrough](docs/MODEL_TO_RENDER.md) links the topic guides and two editable scenes; [troubleshooting](docs/TROUBLESHOOTING.md) covers selection, previews, textures, output, schema and recovery.
- [x] Python SDK reference generated from schemas and examples. `tools/generate_commands.py` emits `docs/COMMAND_REFERENCE.md` and typed command/action wrappers; registry integration tests and the generated-reference check validate freshness. Connection/query/job examples live in `docs/AGENT_API.md`.
- [x] MCP/agent reference with tool contracts and recovery patterns in docs/AGENT_API.md.
- [x] A command search page listing every action, default shortcut per preset, context, and API name. [Offline action search](docs/ACTION_SEARCH.html) is generated from the native registry and the shipped presets; the existing generated-reference CI check also verifies its freshness.
- [x] A small set of reproducible learning projects checked into `examples/`. The [three editable lessons](examples/LEARNING_PROJECTS.md), generator, and CI check are present and verified locally. `python examples/learning_projects.py --check` reproduced all three starting states, solved each exercise, and matched the documented topology counts.
- [x] Changelog entries that call out schema, keymap, and API compatibility changes. `CHANGELOG.md` records migrations, preset overrides, registry/API additions, and per-milestone limitations.

---

## 15. Milestones and release gates

### Milestone 0 — Charter and spike

- [ ] Complete the decisions in Sections 1 and 2.
- [x] Build a window with a viewport, outliner placeholder, properties placeholder, and timeline placeholder. The production native shell and GPU smoke captures show all four regions with working controls.
- [x] Render a colored triangle and a lit cube through the intended graphics path. Both fixtures passed using production wgpu pipelines and [GPU readback](docs/acceptance/RENDER_AND_VIEWPORT_20261209.md).
- [x] Prove one command can be issued by UI, CLI, and a tiny Python/client script.
- [x] Record technical unknowns and decide which are allowed to remain experimental.

**Gate:** a new contributor can build and run the application, issue a command, and understand the repository layout.

### Milestone 1 — Scene and viewport vertical slice

- [x] Create/open/save a native project.
- [x] Create, select, duplicate, delete, hide, and transform a cube.
- [x] Navigate the viewport and use the outliner.
- [x] Undo/redo every scene change.
- [x] Inspect the scene through the CLI and API.

**Gate:** a user can create and save a simple scene without data loss.

### Milestone 2 — First modeling slice

- [x] Enter vertex, edge, or face component mode and pick components in the viewport or explicit ID list.
- [x] Implement region extrude, individual convex-face inset, and basic quad loop cut with numeric input.
- [x] Implement one-segment all-edge bevel with numeric width and undo.
- [x] Implement the restricted selected-edge bevel slice with native, Python, and MCP paths.
- [ ] Finish advanced bevel/extrude/inset/loop options in Section 6.
- [x] Add read-only mesh validation and topology diagnostics for source,
  evaluated, and raw mesh inputs with stable findings, affected IDs, repair
  suggestions, native inspection, CLI, Python, JSON-RPC, MCP, fixtures, and
  atomic read-only tests. Global surface intersections remain explicitly open.
- [x] Run the cube, handle, and chair fixtures through the shared command engine, native smoke, Python/CLI/MCP clients, journal replay, save/reopen, and deterministic CPU renders.
- [x] Add the first Max, Blender, and Maya compatibility bindings.

**Gate:** an experienced modeler can complete the first fixture without opening a menu to discover basic operations.

### Milestone 3 — Modifiers and materials

- [x] Implement the initial Bevel modifier and native inspector.
- [x] Implement the initial Mirror modifier with object-local axes, bisect, merge, clipping validation, visibility controls, and native inspector support.
- [x] Implement the initial Array modifier with linear offset, count, repeated object transform, visibility controls, persistence, and native inspector support.
- [x] Implement the initial Solidify modifier with thickness/offset, boundary closure, persistence, visibility controls, and native inspector support.
- [x] Implement the initial Catmull-Clark Subdivision modifier with bounded viewport/render levels, boundary rules, UV propagation, persistence, visibility controls, and native inspector support; Boolean remains open.
- [x] Add PBR material inspector and viewport preview for scene-linear color, metallic, roughness, emission, and ambient occlusion.
- [x] Add texture loading, UV coordinates, missing-asset reporting, and
  persisted material slots/face assignments.
- [x] Add modifier reorder, mute, viewport/render visibility, and prefix apply.
- [x] Add session-only evaluated-geometry caching keyed by target, frame, and
  modifier prefix; later edits replace only the changed branch while earlier
  prefixes remain reusable, with a bounded per-object cache and
  hit/invalidation regression coverage.
- [x] Export a self-contained glTF fixture and validate the embedded buffer,
  material, camera, light, animation, and multi-primitive face-material structure.

**Gate:** a hard-surface asset can be built non-destructively, shaded, saved, reopened, and exported.

### Milestone 4 — Rendering

- [x] Add one persisted camera, named point lights, an environment color, and validated render settings.
- [x] Implement a deterministic CPU ray tracer for the supported triangle/material subset with a triangle BVH.
- [x] Add cancellation/progress hooks, deterministic seed, atomic PNG output, and explicit overwrite protection.
- [x] Expose still rendering through CLI, Python, JSON-RPC, MCP, and the native toolbar; camera/light/output settings are editable in the native Render panel.

**Gate:** the same saved project produces a useful viewport preview and a repeatable headless render.

### Milestone 5 — Animation and deformation

- [x] Add timeline, transform keyframes, linear/stepped interpolation, shape keys, and persisted playback range/FPS controls.
- [x] Add frame evaluation, single-frame rendering, and frame-range rendering through CLI, Python, JSON-RPC, MCP, and the native timeline.
- [x] Add native current-frame pose editing with an explicit Auto-key policy and draft-safe undo/save behavior.
- [x] Save/reopen animation and export supported transform and compatible named
  shape-key morph animation to glTF. Overlapping targets, nonlinear modifiers,
  and mixed weight interpolation have explicit fallback warnings; morph import
  remains open. See `docs/INTERCHANGE.md` and Section 9.2.

**Gate:** a user can create and render a short deformation animation without data loss.

### Milestone 6 — Agent-ready alpha

- [x] Stabilize command schemas and versioning with an explicit compatibility
  contract across JSON-RPC, Python, MCP, CLI, native project migrations, and
  strict command-log replay.
- [x] Implement CLI, Python SDK, local command service, and MCP adapter for the supported development commands.
- [x] Add an opt-in local bridge so Python and MCP can work in the running native document with shared history and draft guards.
- [x] Verify dry runs, revision checks, scene inspection, deterministic render artifacts, and shared save/reopen in headless/native integration tests.
- [x] Add transport-level render progress/cancellation with polling and opt-in
  push notifications. Scene/native registry discovery, generated Python wrappers,
  native action execution, and command-log export/replay are implemented.
  Complete RPC/MCP adapter generation remains open in Section 11.5.
- [x] Complete agent workflow examples and failure-recovery tests through the
  documented Python fixture, command-log replay, stale-revision/validation
  checks, missing-asset diagnostics, and render cancellation coverage.
- [ ] Package and publish the versioned SDK, CLI, bridge, and MCP adapter with a supported compatibility policy. The verified V14 development package contains the matched tools and candidate policy; supported public publication and its support decisions remain open.

**Gate:** an agent can create, inspect, modify, render, and save a project while
verifying the result without UI access, either headlessly or in an explicitly
connected native editor. Long jobs must report progress and support cancellation;
commands must be versioned and exportable for replay before calling this an alpha.

### Milestone 7 — Human-ready public alpha

- [ ] Finish the three keymap presets and editor. Profile selection, editable overrides, keymap exchange, and synthetic profile coverage exist; the same-build four-tool native fixture passed, and the Windows document-safety fixture passed; broader navigation and input acceptance remain open.
- [ ] Complete onboarding, help, recovery, accessibility basics, and documentation. Guides, onboarding, recovery, and synthetic semantic/focus tests are implemented; actual keyboard-only and NVDA/Narrator traversal are not accepted.
- [ ] Run expert workflow review and fix high-severity friction. Max, Blender, and Maya review rows remain open in [V15 status](docs/acceptance/V15_STATUS.md).
- [ ] Publish a versioned alpha with known limitations and sample projects. V14 fresh-extraction verification is development-package evidence; native, reader/expert, performance, minimum-support, public contacts, and publication decisions remain open.

**Gate:** external testers can install the build, choose a familiar preset, complete a guided task, and report issues with enough diagnostic context to reproduce them.

---

## 16. First vertical slice: start here

This is the smallest sequence that proves the product direction before investing in every subsystem.

- [x] Create the Cargo workspace and CI skeleton.
- [x] Open a `wgpu` window with an `egui` shell and a simple camera.
- [x] Define UUIDs, scene revision, command envelope, structured errors, and transactions. The [vertical-slice contract](docs/AGENT_API.md#document-identity-and-transactions) was exercised against the release CLI: distinct project UUIDs, project/revision conflicts, atomic rejection of a partial batch, one Undo for two commands, and save/reopen identity. Per-entity UUIDs in Section 3 remain separate.
- [x] Implement one mesh primitive (cube), render mesh extraction, object selection, and transform gizmo. Core primitive/workflow tests and native all-profile selection/transform event tests cover this slice.
- [x] Implement save/open for the smallest native scene schema.
- [x] Implement editable topology for the cube and face selection.
- [x] Implement face extrude with numeric input and undo.
- [x] Implement inset with numeric input and undo.
- [x] Implement a basic quad loop cut with edge discovery, numeric position, topology mappings, and undo.
- [x] Add one evaluated Bevel modifier and a PBR base-color/metallic/roughness material path.
- [x] Render the asset in the viewport and headlessly to PNG. Native GPU captures and the modeling-workflow CPU PNG comparisons cover the same saved fixtures.
- [x] Expose the same operations through ezee run, a Python script, and MCP tools.
- [x] Add the Max, Blender, and Maya bindings for select/move/rotate/scale/edit mode.
- [ ] Record a five-minute demo and use it to identify the first usability problems.

Do not expand this slice until it is stable, repeatable, and pleasant. It is the reference implementation for the architecture and the basis for the first public screenshot.

---

## 17. Risks and mitigations

| Risk | Early signal | Mitigation |
|---|---|---|
| Scope becomes a Blender clone | New work is justified only by feature-count comparisons | Keep a written first-release promise and defer unrelated systems |
| UI and agent APIs diverge | A feature works by clicking but has no command or schema | Route all edits through the command registry |
| Topology becomes impossible to evolve | IDs break after every edit or modifiers need special cases | Define remapping, validation, and editable/evaluated mesh boundaries early |
| Renderer consumes the project | Viewport work blocks modeling for months | Ship a useful raster viewport first and isolate final rendering |
| Keymap compatibility creates conflicts | Presets require hard-coded exceptions | Use context-aware data-driven keymaps and action search |
| Python embedding destabilizes the app | Interpreter or plug-in crashes take down the UI | Start with an out-of-process SDK and add embedding later |
| Agent commands are too opaque | Agents cannot verify what changed | Return affected IDs, revision, warnings, digests, and artifacts |
| Performance collapses on ordinary meshes | Small edits rebuild the whole scene | Cache evaluated branches and benchmark every topology operation |
| File format locks in bad choices | Early projects cannot migrate cleanly | Version schemas and write migrations from the first saved file |

---

## 18. Definition of done for any feature

- [ ] The user-facing behavior and intended context are documented.
- [ ] The command has a stable name, version, input schema, output schema, and structured errors.
- [ ] The operation is undoable and transactional.
- [ ] UI, CLI, Python, and agent paths either support it or document why they do not yet.
- [ ] Unit, integration, and edge-case tests exist.
- [ ] A saved project containing the feature can be reopened.
- [ ] Progress and cancellation exist when the operation can be slow.
- [ ] The relevant Max, Maya, or Blender terminology and keymap behavior is documented.
- [ ] Performance is measured on a representative fixture.
- [ ] The manual and changelog are updated.

---

## 19. Working backlog after alpha

Keep these ideas visible without allowing them to displace the first-release promise:

- [ ] UV unwrap and UV editor improvements.
- [ ] More robust booleans and mesh repair.
- [ ] Curve and surface modeling.
- [ ] Retopology and shrinkwrap workflows.
- [ ] Constraints, drivers, and a basic armature system.
- [ ] More animation editors and NLA-style clips.
- [ ] Additional render backends and GPU denoising.
- [ ] Node-based materials after the principled workflow is stable.
- [ ] Scriptable custom tools and a versioned extension API.
- [ ] Collaborative review and remote rendering only if a real workflow requires them.

---

## 20. Current status

- [x] Product direction: Rust core with Python/CLI/agent access.
- [x] Human usability: familiar Max, Blender, and Maya presets are part of the product contract.
- [x] This roadmap created as the working checklist.
- [x] Repository initialized.
- [x] Milestone 0 started.
- [x] Shared native-document access through Python/MCP is implemented and verified with a real GPU editor test.
- [ ] First vertical slice complete.

The shared Rust core, CLI, synchronous/asynchronous Python SDK, MCP adapter,
and native wgpu editor support four primitives; source component selection and
transforms; extrude, inset, loop cut/slide, selected-edge Connect, supported
bevel, weld, bridge, fill/triangulate/dissolve, detach/attach, and explicit
freeze/reset workflows.
Nine modifier types are implemented: Bevel, Mirror, Array, Solidify, Subdivision,
Weighted Normal, XForm, Simple Deform and Boolean. Shared PBR materials, material slots,
UV0/base-color textures with island and independent-corner editing,
deterministic CPU PNG still/range rendering, and
transform/shape-key/property animation use the same document engine.

Native files write schema 22 and migrate schemas 1–21 in memory. glTF/GLB import and
export support the documented subset, including compatible morph export and
portable base-color images; OBJ/MTL import has explicit units/up-axis conversion. Native
Open/Close guards, timed autosave/recovery, and atomic saves protect documents.
Four session profiles (3ds Max, Blender, Maya, EZEE) and separate shortcut
overrides persist in local settings.

The opt-in loopback bridge now lets Python and MCP edit that same native
document, use shared undo/redo, inspect editor state, and render committed
snapshots without blocking the UI. The full Rust and Python suites, generated
registry checks, and real native GPU bridge integration provide the verification
gates; current counts and artifact evidence are recorded in the progress document.
On December 9, the retained Windows CLI reported **120 scene commands and 59 native actions (179 registry entries)**. The [Windows document-safety run](docs/acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md) and [three-preset modeling run](docs/acceptance/PROFILE_MODELING_MATRIX_20261208.md) passed on the retained editor. The source also passed the [render-startup and GPU viewport checks](docs/acceptance/RENDER_AND_VIEWPORT_20261209.md). The versioned release figures below are historical.

The November 11 source added Quadrangulate, multi-key offset retiming, and face/corner
normal diagnostics alongside intact UV island packing, committed-key
duplication, Face orientation, selected-edge Connect, independent UV corners,
and textured alpha visibility/shadows. The generated registry contains
**107 scene commands / 56 native editor actions / 163 entries**. Current focused
core checks pass **186 tests / 1 ignored**, native passes **320 / 24 ignored**,
focused Python/API passes **40/40**, full release-backed Python passes
**359 / 2 skipped**, and real GPU display/rendering checks pass **11/11**.
The preceding complete core run passed **771 / 5 ignored**; its dated evidence
is retained above. Final release runtime and fresh package checks pass for the
`20261111-quadrangulate-retime-normals` slice. Its archive and workspace-root
binaries expose **107/56/163**. The preceding `20261111-island-keys-orientation`
archive retains **106/55/161** and release-backed Python **355 / 2 skipped**;
its historical hashes and evidence remain in its dated release report.
Earlier delivered work includes
component transforms, topology fill/triangulation, multiple loop cuts, lasso
component selection, interactive loop placement, absolute loop-cut offsets,
existing-edge slide for neighboring quad loops, basic primitives,
extrude/inset region and individual options, native increment snapping,
custom bevel profiles with selectable miters and local clamping,
planar edge/vertex dissolve with compatible corner data and safe shape cages,
open-surface bevel, source-face detach/copy, object attachment with explicit evaluated baking,
non-destructive transform freeze, explicit reset, editable XForm modifiers,
glTF morph export, portable glTF base-color texture import/export,
read-only topology diagnostics with seven fixtures, disposable modeling previews,
and shared command-journal
export/replay. Compact summaries and bounded world-space wireframes now use
the same read-only protocol across CLI, Python, MCP, and the native bridge,
with exact filtered bounds, explicit omissions, and committed-state safety.
See
[current progress](docs/PROGRESS.md) for evidence and limits.

Next: record the five-minute artist demo, complete broader native input and agent-conflict checks,
conduct expert preset review and accessibility checks; measure reference-machine performance and
verify a supported versioned alpha package. The conservative
`tools/verify_native_os_input.py` preflight/dispatch tool is documented in
`docs/NATIVE_OS_INPUT.md` and covered by 68 focused Python regression tests, but it does
not claim semantic acceptance. Scripted prop/handle/chair fixtures, native action
execution, in-app getting-started help, three transition guides, compact summaries,
and bounded wireframes are already delivered. Broader
concave/saddle bevel, broader Boolean qualification, broader Knife cutting,
broader curved-chart flattening and automatic packing, animation clips,
morph import, HDR IBL/reflection parity, and additional modifiers remain
open. This roadmap
and the public-alpha gates remain active.








