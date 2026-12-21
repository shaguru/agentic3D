# Changelog

## Rolled sheet edge — 2026-12-11

- Extend one edge of a single planar polygon into a quarter-round lip with a chosen radius, segment count, and side. Available in the editor source and through `mesh.roll_boundary_edge`. See the [modeling guide](docs/MODELING_BEVEL_BOUNDARY.md#roll-a-single-sheet-edge). The retained release predates this feature.

## Render startup and Boolean cycle diagnostics — 2026-12-09

- Asynchronous still and range requests now return the queued job with its effective camera, sample count, dimensions and zero progress. Polling returns the current state, including for jobs that finish immediately. See the [agent API](docs/AGENT_API.md).
- Boolean dependency errors now identify only the closed loop of object IDs. Objects that lead into the loop no longer appear as if their references need changing.
- The retained Windows build passed the [document-safety fixture](docs/acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md). The new render response and cycle diagnostic are in source.

## Explicit object-origin placement — 2026-11-21

- Add `scene.set_origin` for atomic mesh-local origin placement, preserving
  base and animated world-space geometry while updating shape keys and authored
  transform keyframes.
- Reject modifier-bearing objects and non-finite pivots without partial scene
  changes; add the native **Origin to bounds center** control.
- Regenerate Python, CLI, MCP, schema, registry, and command references; the
  registry is now **120 commands / 59 actions / 179 entries**.
- Verify origin core coverage (**2/2**), generated registry/contract tests
  (**6/6**), native panel suites (**41/41** animation, **29/29** UV), app
  compilation, rebuilt binaries, generator parity, and targeted rustfmt.

## Native keymap smoke acceptance � 2026-11-21

- Verify the running Windows editor can switch among 3ds Max, Blender, and Maya
  presets and visibly reports the active profile.
- Verify real keyboard input routes Max `R` to Scale, Blender `G` to Move, and
  Maya `W` to Move without changing the scene during the smoke run.
- Record the bounded evidence in
  `docs/acceptance/KEYMAP_NATIVE_SMOKE_20261121.md`; the complete modeling
  fixture and screen-reader/public-alpha gates remain open.

## Native modeling fixture smoke � 2026-11-21

- Record a clean Maya native replay of bevel, extrude, inset, and loop cut,
  including native Undo back to the base cube; capture the visible topology
  changes in `docs/acceptance/MODELING_FIXTURE_NATIVE_SMOKE_20261121.md`.
- Record Blender Extrude, Inset, and Loop Cut through native controls and the
  current real-Windows finding that `Ctrl+R`/`Ctrl+B` arrive as unmodified
  Rotate/Box Select in the editor.
- Extend `tools/verify_native_os_input.py` with `b` and `i` virtual-key entries
  so modifier-chord dispatch can be recorded independently of semantic
  acceptance. The complete three-profile fixture remains open.

## Animation action assignment � 2026-11-21

- Add `animation.assign_action` for atomic assignment of a named transform and
  shape-key action to an object, with source-object validation and target
  shape-key matching by stable ID or name.
- Add native **Assign to active** Animation Library control through the guarded
  typed command executor.
- Regenerate Python, CLI, MCP, schema, registry, and command references;
  registry counts are now **119 commands / 59 actions / 178 entries**.
- Verify the core command suite (**2/2**), native animation suite (**41/41**),
  generated parity, and Python registry/contract tests (**6/6**).

## Direct named-UV transforms and synchronized contracts � 2026-11-21

- Add `mesh.named_uv_transform` for atomic translation, rotation, scale, and
  pivot edits on persisted named UV sets, with optional mapped-face scope and
  seam preservation.
- Add native UV Layout controls for the transform fields and route the action
  through the guarded typed command executor.
- Regenerate the Python, CLI, MCP, schema, registry, and reference surfaces;
  the registry is now **118 commands / 59 actions / 177 entries**.
- Verify core named-UV and command execution (**8/8**), native UV panel
  coverage (**29/29**), generator parity, targeted formatting, compileall,
  and Python registry/contract tests (**6/6**).
- Keep the alpha estimate at roughly **70%** overall and **80�85%** for core
  functionality while native OS-input, accessibility, expert-workflow,
  presented-performance, support, and publication gates remain open.

## Animation clips, named UV sets, and generated-contract verification — 2026-11-14

- Persist named animation actions and clips with transform/shape-key tracks,
  explicit clamp/loop sampling, independent duplication, validation, and
  save/reopen coverage.
- Persist additional named UV sets with per-set seams, atomic updates, legacy
  compatibility, and topology pruning/inheritance.
- Regenerate the Python, MCP, command, and registry surfaces from the rebuilt
  CLI; the generator check and current-binary contract suite pass **15/15**.
- Expose the persisted animation library and named UV sets through five typed,
  replayable commands; registry output is now **117 commands / 59 actions /
  176 entries**, with focused command save/reopen and inspection coverage.
- Refresh modeling fixture digest checkpoints for the persisted seam field and
  keep conformal-unwrap identity checks explicit about the derived seam index.
- Add the first native authoring surface: timeline action/clip capture,
  duplication and range mapping, plus UV0-to-named-set copy, inspection and
  clear controls. Existing public-alpha acceptance gates remain open.

## Persisted UV seams, registry contracts, and release policy — 2026-11-14

- Persist UV0 seam edges through save/reopen, UV edits, attach, modifier
  evaluation, and topology pruning; malformed UV inputs remain atomic.
- Derive CLI help counts from the shared command/native-action registries and
  add schema/result/permission parity tests for the combined discovery surface.
- Regenerate the Python command/action facades and command, registry, and MCP
  references from the current registry.
- Add semantic names and visible focus outlines to component-transform controls.
- Record candidate platform, color-management, topology, and local diagnostic
  policies in decisions 0048–0051. Additional named UV sets and native/public-
  alpha acceptance remain open.

## Alpha-readiness verification and native accessibility/performance contracts — 2026-11-14

- Add visible keyboard focus semantics to the remaining modeling operation
  selectors and toggles, including miter, boundary, Boolean, Attach, Extrude,
  Bevel clamp, preview, and Loop Cut controls.
- Harden the opt-in large-mesh viewport benchmark with validated triangulated
  fixtures, source digests, independent cold/warm cache deltas, and raw timing
  summaries. The GPU benchmark remains separate from OS-input and FPS claims.
- Synchronize the generated Python/native-action/MCP/reference surfaces against
  the release CLI and document the deterministic agent preflight for Codex and
  Claude Code workflows.
- Pass the full native app suite (**469 passed / 24 ignored**), Python contract
  tests (**84 passed**), formatting, generated-surface check, and taxonomy audit.
- Deliver one fresh release candidate:
  `artifacts/ezee-3d-0.1.0-dev-20261114-alpha-readiness.zip`.
  Archive SHA-256: `91291e5dc01e86bf6d83ada8df02e26cf954b285f20fc8bfd711686efd573895`.
  Fresh extraction verifies schema 22, registry 112/59/171, the bounded-deform
  SDK example, launcher, native Simple Deform smoke, and human guide.
- Real Windows capture still times out and exposes only window chrome; native
  OS-input, screen-reader, expert, performance, and public-alpha gates remain
  open.

## Surface snapping, bounded deformation and modifier discovery — 2026-11-14

- Add optional source-face Move snapping with captured constrained witnesses,
  clipping/occlusion, priority, saved preferences and guarded history.
- Add Simple Deform axial limits and smooth falloff in the core, native draft
  controls and sync/async Python, generated CLI and MCP contracts. Legacy
  omitted defaults preserve their serialization and digest behavior.
- Replace the flat modifier add list with grouped, searchable registry-driven
  discovery. Familiar aliases include Chamfer, Shell, TurboSmooth and XForm.
  Keyboard selection returns through the existing guarded editor commands.
- Add a bounded animation example and integrated native workflows. Source tests
  pass; final release/runtime/package status is recorded in `docs/PROGRESS.md`.
- Deliver the verified Windows candidate `ezee-3d-0.1.0-dev-20261114-surface-
  bounded-modifiers.zip`; retain the prior Boolean/edge/preferences package as
  fallback. Fresh extraction verifies all shipped bytes, journals and captures.

## Live Boolean modifiers, edge snapping, and saved snap preferences — 2026-11-11

- Add live Union, Intersection and Difference modifiers with operand references,
  explicit cut-material mapping, stack controls and correctable native drafts.
- Evaluate transitive Boolean dependencies consistently in the viewport, picking,
  snapshots, render/export, CLI, sync/async Python and MCP. Moving targets and
  cutters use disposable native previews matching Apply and Save.
- Repair false distant/rotated-solid refusals; preserve the exact legacy box
  backend and reject unsupported geometry explicitly.
- Add visible source-edge Move snapping with constrained perspective-correct
  witnesses and vertex/edge/grid/increment priority across all hotkey profiles.
- Persist snap modes, increments, grid step and source-target radii with strict
  validation, legacy defaults and atomic device-preference saves.
- Verify 315 broad core tests, the final Freeze/transform regressions, 449 native
  tests, and 409 Python tests against debug and release. Eight native workflows
  per configuration, live Python bridge edits and exact legacy byte parity pass.
  Deliver one verified portable build with 716 unchanged files, 26 sample hashes,
  18 journal replays, shipped SDK/examples, native workflows and live bridge
  edits. Retain the previous verified fallback. See `docs/PROGRESS.md` and
  `artifacts/validation-boolean-edge-prefs-20261111.json`.

## Native export, grid snapping, and additive morph import — 2026-11-11

- Add native glTF/GLB Export with background preparation, named keyboard
  controls, explicit replacement review, cancellation and stale-output guards.
- Add absolute world-grid snapping for axis/plane Move with rotated Local
  constraints, captured settings and vertex/grid/increment priority.
- Import editable additive POSITION morph targets and signed default/animated
  weights from glTF/GLB; preserve overlaps and legacy shape behavior.
- Add native mode-aware weight editing and a reusable morph-import example.
- Verify 94 focused core tests, 413 native tests and 401 Python tests on both
  debug and release; package and freshly verify the Windows development build
  with 17 journal replays, sample hashes, examples, launchers and native workflows.
  See `docs/PROGRESS.md` and `artifacts/validation-export-grid-morph-20261111.json`.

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
the completed delivery. GLB export, glTF morph import and the overall roadmap
remain open.

## Intersecting Knife, planar Move, and OBJ conversion — 2026-11-11

- Intersecting Knife cuts on convex planar source faces, sharing interior
  vertices and preserving source-face attributes.
- XY/XZ/YZ Move handles with per-channel snapping and guarded native gestures.
- Explicit OBJ source units/up-axis conversion with native controls and agent
  APIs. Defaults preserve prior import geometry.
- Verify focused core **196 / one ignored**, full native **361 / 24 ignored**,
  full release-backed Python **375 / two skipped**, seven release native
  workflows, both SDK examples, generated parity and formatting. Registry
  **109/57/166**, schema **22**. Freshly verify the `20261111-knife-planar-obj`
  portable ZIP: binary hashes, demos/launchers, SDK examples, thirteen journals
  (154 entries), assets, agent snapshot parity, native workflows and guide.
  Extracted captures were inspected; workspace executables match the package.

## Conformal UVs, timeline gestures, and background renders — 2026-11-11

- Add a conformal unwrap command for complete mapped disk charts with native
  preview and shared agent APIs.
- Add timeline box selection and drag retiming through staged preview/Apply.
- Move native still rendering and PNG preparation into a cancellable worker
  with progress and guarded atomic publication.
- Pass focused core **228**, full native **349 / 24 ignored**, GPU resource
  replacement, full release-backed Python **366 / two skipped**, generated API
  parity, and seven native runtime workflows. Registry **109/57/166**, schema
  **22**. Freshly verify the `20261111-conformal-drag-render-jobs` portable ZIP,
  all three new demos, eleven journals (147 entries), assets, agent snapshot,
  native workflows, getting-started help, and exact binary hashes. Workspace
  executables match. See the new acceptance report and validation JSON.

## Knife paths, key time scaling, and depth of field — 2026-11-11

- Add explicit per-face Knife chords with shared source-edge split points,
  neighboring-face repair, attribute/material propagation, native path picking,
  numeric controls, and shared agent command `mesh.knife`.
- Add selected-key time scaling/reversal about an explicit pivot through the
  existing guarded preview/Apply/Save/history path.
- Add deterministic thin-lens camera depth of field, native lens settings,
  actual-camera render metadata, and CPU preview lens preservation. Zero
  aperture retains exact pre-change pinhole pixels.
- Write schema 22; older projects migrate to pinhole defaults without changing
  their source files. Registry **108 commands / 57 actions / 165 entries**.
- Focused core validation passes **244 / one ignored**, full native
  **332 / 24 ignored**, and real GPU **11/11**. Generated APIs and formatting
  pass; all 28 modeling checkpoints preserve source/evaluated geometry and
  command bytes. Release-backed Python passes **363 / two skipped**; all three
  new runtime workflows and four existing regressions pass. Inspect captures
  and regenerate ten examples/schema22 journals. Release modeling comparison
  passes 56 checkpoints and 16 pixel comparisons with zero differences.
- Ship and freshly verify the portable `20261111-knife-scale-dof` package:
  executable hashes, schema/registry, all three new samples/launchers, ten
  bundled journal replays, agent snapshot, native smokes, and getting-started
  guide pass. Inspect extracted captures and refresh workspace-root binaries.
  See `docs/acceptance/RELEASE_GATE_20261111_KNIFE_SCALE_DOF_REPORT.md`.

## Quadrangulate, multi-key retiming, and normal visualization — 2026-11-11

- Add deterministic selected-triangle Quadrangulate with native previews,
  preserved convex planar surfaces/corner attributes, protected seams/material
  boundaries, topology lineage, and shared Python/CLI/MCP access.
- Add native multi-key selection across tracks and signed offset retiming with
  disposable preview, collision/float/stale guards, atomic Apply/Save, and one
  undo step. Preserve original values/interpolation and support simultaneous
  moves into selected keys' vacated frames. Protect close authored keys through
  exact source selection and command-tolerance removal guards.
- Add session-only face/corner normal diagnostics, world-unit length, separate
  through-surface display, bounded cached lines, and visible budget status.
- Validation: core **139 unit / 8 new topology / 39 neighboring tests** with one
  optional benchmark ignored; native **320 passed / 24 ignored**, animation
  **27/27**, Python **359 passed / 2 skipped**, and real GPU **11/11**.
  Generated APIs and formatting pass. Final release captures and the 56-case
  modeling/profile matrix pass. Ship and freshly verify the portable
  `20261111-quadrangulate-retime-normals` package: executable hashes, registry,
  bundled SDK workflow, all three sample/launcher mappings, native smokes, and
  getting-started launcher pass. Workspace-root executables match. See
  `docs/acceptance/RELEASE_GATE_20261111_QUADRANGULATE_RETIME_NORMALS_REPORT.md`.
- Registry **107 commands / 56 native actions / 163 entries**; schema **21**.
- Fresh Windows observation of the preceding verified package exposes the
  full named control tree. Both captures still time out; no OS input was sent
  and screen-reader/native workflow acceptance remains open.

## Intact island packing, key duplication, and face orientation — 2026-11-11

- Add `mesh.uv_pack_islands`, native guarded Pack islands, sync/async Python
  helpers, generated API/CLI/MCP parity, and a replayable checker example.
  Preserve island shape and seams; reject partial charts and unsafe output.
- Add committed-key duplication with an explicit empty destination, candidate
  preview, preserved values/interpolation, collision/stale guards, and shared
  Apply/Save/history behavior for transform, shape, and typed property tracks.
- Add session-only blue/red Face orientation display using evaluated winding,
  opaque depth, retained selection/source-cage feedback, and keyboard controls.
- Validation: focused core **167 tests**, native **303 passed / 21 ignored**,
  focused Python/API **40/40**, real GPU **9/9**, generated APIs, and formatting.
  Complete Python against release CLI **355 passed / 2 skipped** and native
  runtime UV **20 cases across four profiles** also pass. Fix property-selector
  width feedback and preserve selected diagnostic hues. Final release runtime
  captures and all three release-backed sample workflows pass.
- Ship and freshly verify the Windows portable
  `20261111-island-keys-orientation` package: both release hashes, bundled
  SDK/sample assets, schema/registry, native UV smoke, and getting-started
  launcher pass. Refresh workspace-root executables to match. See
  `docs/acceptance/RELEASE_GATE_20261111_ISLAND_KEYS_ORIENTATION_REPORT.md`.
- Registry **106 commands / 55 actions / 161 entries**, project schema **21**.

## Selected-edge Connect, UV corners, and texture alpha — 2026-11-11

- Add `mesh.connect_edges` for explicit interior/boundary edge selections,
  rings, and disconnected sets, with 1–64 segments, slide, attribute and
  topology lineage, endpoint triangulation, and atomic validation.
- Add native **Connect selected edges...** previews and sync/async Python
  helpers. The new interior Connect example verifies history, reopen, replay,
  and a rendered material-band result.
- Add independent native UV corner selection and editing by face ID/corner
  index, stable overlap cycling, pointer dragging, keyboard-accessible handles,
  and numeric U/V/delta controls. Guarded `mesh.uv_set` drafts preserve seams and
  unaffected corners through Apply/Save/Reset, history, and source changes.
- Add base-color texture alpha to CPU/GPU visibility and shadows, including
  mode/factor/transmission behavior, linear alpha in sRGB maps, texture reload,
  repeated UVs, face slots, and bounded GPU storage with fallback/recovery.
  Preserve opaque shadow-cache reuse across UV edits. Add a patterned-alpha
  sample and prepare both new sample launchers for the next package.
- Current validation: native **294 passed / 19 optional tests ignored**,
  modeling/profile smoke screenshots **52/52**, UV corner/profile smoke
  **12/12**, focused Python/generated-registry/MCP **39/39**, and focused core
  topology/registry **55 passed / 2 manual benchmarks ignored**. Complete Python
  **351 passed / 2 skipped**, final focused renderer core **26/26**, real GPU
  renderer **18/18**, complete core **771 passed / 5 ignored**, generated APIs,
  and formatting pass. This slice ships in the superseding verified
  `20261111-island-keys-orientation` package above.
- Source registry: **105 commands / 55 actions / 160 entries**; native project
  schema remains **21**. The preceding `20261111-uv-blend-connect` package retains
  its historical registry **104/55/159**, hashes, and results; the package above
  supplies the newer binaries.

## UV unwrap, bounded transparency, and boundary Connect — 2026-11-11

- Add native **Unwrap islands**, bounded seam authoring/clearing, arbitrary-angle
  island rotation, and connected-chart projection with guarded UV drafts.
- Add validated keymap contexts and portable pointer-trigger descriptions.
- Add material normal/height maps and explicit AlphaMask/Opaque/Blend modes,
  bounded CPU transmission, and native material controls.
- Fix GPU blended-layer ordering with global camera-depth sorting, per-face
  material resolution, and geometry-cache reuse. Intersecting/cyclic transparent
  polygons, refraction, and texture-alpha masking remain open.
- Add `mesh.connect_boundary_edges`, generated agent APIs, and native Edge-mode
  **Connect boundary edges...** controls with preview, Apply/Cancel/Save, and
  history. This creates one planar boundary quad; interior-edge Connect remains
  planned.
- Add a reproducible Connect project/PNG/journal example and portable demo
  launcher. Preserve historical package registry counts in prior reports.
- Integrated validation: native **281 passed / 16 optional tests ignored**,
  Python **348 passed / 2 skipped**, five focused GPU checks, six mesh-cache
  tests, generated APIs, and formatting. The unchanged core suite has
  **755 passed / 5 ignored**. Registry: **104 commands / 55 actions / 159 entries**;
  native project schema remains **21**.

## Multi-object transforms, UV islands, workspace access, and agent integration — 2026-11-10

- Add workspace manager focus traversal, semantic labels/values, visible focus,
  owned Escape, and suppression of global modeling shortcuts.
- Add native Grid pack to the UV Layout panel with cell padding, selected-face
  scope, source/candidate preview, Apply/Reset, atomic Save, and history guards.
- Add seam-safe UV-island selection and translation through the staged UV
  transform path, with deterministic replace/add/subtract selection semantics.
- Add staged `Rotate island 90°` around a finite selected-island pivot and
  spatial Arrow-key axis-widget navigation that skips empty cells safely.
- Add observer-supplied screen-reader evidence validation without promoting
  native OS/NVDA/Narrator acceptance gates.
- Add persisted `scene.transform_objects` with atomic explicit final TRS batches,
  native selected-object Move/Rotate/Scale routing, and generated agent parity.
- Refresh canonical fixture digests for persisted multi-object selection.
- Integrated native validation: **263 passed / 10 GPU ignored**. Complete core
  validation passes **745 tests / 5 ignored**, including **139 unit tests**.
- Add real Python/MCP/CLI lifecycle and atomicity tests for object selection,
  multi-object transforms, and UV packing; release Python validation passes
  **304 passed / 2 skipped**; native acceptance tooling passes **65/65**.
- Build and verify the Windows test archive
  `artifacts/ezee-3d-0.1.0-dev-20261110-transforms-uv-islands-v6.zip` with schema 21,
  registry 103/55/158, packaged Python workflow, native UV preview, and guide
  launcher. Exact evidence is in
  `docs/acceptance/RELEASE_GATE_20261110_TRANSFORMS_UV_ISLANDS_REPORT.md`.

## Workspace layout, multi-object selection, preselection, and UV foundation — 2026-11-07

- Add persisted Modeling, Animation, and Focused workspace layouts with a
  native selector/editor, panel visibility and dimensions, reset, and atomic
  backup-protected persistence. Layout state remains outside scene history and
  digests.
- Add persisted multi-object selection through `scene.select_objects` with
  replace/add/subtract operations, active-object focus, native outliner and box
  selection, undo/redo, save/reopen, digest, and journal replay. Multi-object
  transforms and component edits remain scoped to the active object.
- Add session-local object/vertex/edge/face preselection with project,
  revision, camera, and clipping freshness guards, deterministic rejection
  feedback, and cyan edge/face hover highlighting.
- Add deterministic core `Mesh::pack_uv0_grid(face_ids, padding)` with stable
  ID ordering, aspect-preserving cells, seam preservation, partial mapped-face
  support, and atomic validation. The persisted `mesh.uv_pack_grid` command,
  core metadata, undoable scene lifecycle, and regenerated Python/MCP/CLI/
  reference surfaces are included; an interactive UV editor remains open.
- Focused validation: multi-object **3/3**, viewport/preselection **44 passed /
  10 GPU ignored**, and UV **16/16**. Generated surfaces verify; complete
  suites and the next Windows package are pending integration.

## Rendered preview and advanced selection slice — 2026-11-07

- Add asynchronous bounded CPU Rendered Preview with perspective and
  orthographic projection, saved PBR scene inputs, stale-job cancellation,
  settle debounce, viewport status, repaint signaling, and accessible mode
  controls. Draft edits and X-ray/cavity effects use Material Preview while
  traced compositing is unavailable.
- Add crossing box selection and swept paint selection for component modeling,
  with four-profile shortcuts, visibility policies, cancellation, and one-step
  undo behavior.
- Add deterministic typed `selection.shortest_path` for vertex and edge
  endpoints, including generated Python/CLI/MCP surfaces and native
  `Shift+P`; crossing selection is available as `Shift+X`.
- The slice contains **100 commands, 55 actions, and 155 entries**. Release
  validation passes with native **247 passed / 10 GPU ignored**, focused core
  **139 + 14 + 10 passed**, Python **296 cases: 294 passed / 2 skipped**,
  and standard Windows package fresh-extraction verification. The adjacent
  archive checksum and extraction report identify the delivered binaries.

## X-ray, paint selection, and destructive mirror slice — 2026-11-07

- Add session-local X-ray and cavity/outline viewport effects with dedicated
  render paths, topology lines, accessible controls, and scene/history
  immutability.
- Add continuous swept paint selection for vertices, edges, and faces with
  replace, Shift-add, Ctrl-subtract, visible/select-through filtering,
  cancellation, one-step undo, `P` bindings, and generated action metadata.
- Add typed destructive `mesh.mirror` with object-local axes, bisect, clipping,
  merge, merge distance, atomic guards, topology reporting, selection,
  undo/redo, Python helpers, and generated agent surfaces.
- Validation: native app **235 passed / 10 GPU tests ignored**, Python registry,
  MCP, and client **36/36**, mirror core **6/6**. The public registry now
  contains **99 commands, 53 actions, and 152 entries**. The verified package
  is `artifacts/ezee-3d-roadmap-20261107-xray-paint-mirror-final2.zip` with
  SHA-256 `88fbaab36e416e7b6e9c406eaa691d61431944fb712e2a029be8c40a4b734e4c`.

## Selection feedback and human workflow slice — 2026-11-07

- Add circular vertex/edge/face selection with replace, add, subtract,
  visible/select-through filtering, crossing-edge hits, cancellation, and
  undoable commits across the four input profiles.
- Add session-local active-element tracking and gold active-component feedback;
  selected faces/edges/vertices retain distinct selection colors and active-only
  cache changes invalidate correctly.
- Add compact read-only Operation history and persistent Control hints with
  exact accessible Undo/Redo labels and no scene mutation.
- Add `ui.circle_select` to the native action registry and `C` to all four
  component-mode keymap presets.

## Parallel human-workflow and normal-alignment slice — 2026-11-07

- Add typed `mesh.align_normals` with atomic validation, deterministic winding
  and UV-corner correction, authored-normal invalidation, selection, undo/redo,
  and generated Python/CLI/MCP/reference surfaces.
- Add bounded object-mode box/border selection through the active-object path:
  replace selects the frontmost enclosed object, empty replace clears, and
  empty add/subtract are no-ops. Multi-object selection remains planned.
- Add session-local Wireframe, Solid neutral-clay, and Material preview modes
  with accessible controls; Material preview remains the default PBR path.
- Validation: core align normals **4/4**, native box selection **3/3**, viewport
  display modes **2/2**, native app **220 passed / 10 GPU tests ignored**, and
  Python registry/client/MCP **36 passed**. The public registry now contains
  **98 commands, 52 actions, and 150 entries**. The verified Windows package is
  `artifacts/ezee-3d-roadmap-20261107-selection-feedback-final2.zip` with SHA-256
  `6fd60f556ff6b64abf44c5ba3db9a30255c45a3107789e925990bcd6247b992b`.

## Normal recalculation, viewport overlays, and native-input audit — 2026-11-07

- Add typed `mesh.recalculate_normals` with atomic validation, deterministic
  area-weighted authored corner normals, topology/UV/selection/ID preservation,
  undo/redo, and generated Python/CLI/MCP/reference surfaces.
- Add session-local floor, grid, and axes overlay switches with accessible
  labels, independent visibility, and no scene/history mutation.
- Exercise real Windows input delivery against the current app: one foreground
  `Esc` packet dispatched successfully. Semantic workflow observation remains
  open, with `native_os_input_verified: false`.
- Validation: recalculate normals **4/4**, flip normals **5/5**, overlay **2/2**,
  native helper **61 passed**, and native app **217 passed / 10 GPU tests
  ignored**. The public registry now contains **97 commands, 51 actions, and
  148 entries**. The verified Windows package is
  `artifacts/ezee-3d-roadmap-20261107-normals-overlays-final2.zip` with SHA-256
  `54c257a93ed375b05c8a214fee8980608eeb038f35f3a0c35899620cd03855f3`.

## Axis-widget accessibility, flip normals, and seeded modeling invariants — 2026-11-07

- Add AccessKit labels, Button roles, keyboard activation, visible focus, and
  Tab traversal for the seven-view axis widget while preserving camera
  immutability until activation.
- Add `mesh.flip_normals` with selected-region winding and UV reversal,
  derived-normal invalidation, atomic partial-region refusal, and undo/redo;
  synchronize the generated Python, MCP, CLI, and reference registries.
- Add a seeded modeling-invariant campaign for bevel, inset, extrude, and loop
  cut, including valid edits, invalid atomic drafts, topology/selection/
  diagnostic checks, save/reopen parity, and command-log replay.
- Validation passes: axis-widget **5/5**, flip-normal core **5/5**,
  extrude-to-target **2/2**, complete Python **335 passed / 2 skipped**, and
  native app **215 passed / 10 GPU tests ignored**. The public registry now
  contains **96 commands, 51 actions, and 147 entries**. The verified Windows
  package is `artifacts/ezee-3d-roadmap-20261107-modeling-next.zip` with
  SHA-256 `b1af28033afbdb8183661f99c444dfe5918d381201d2bd5f02bc7b9429e05a1c`.

## Viewport orientation, mouse profiles, and extrude-to-target — 2026-11-07

- Add a clickable viewport axis widget for Top, Bottom, Front, Back, Left,
  Right, and User views without direct camera or history mutation.
- Add portable Max, Blender, Maya, and EZEE mouse-navigation profiles with
  configurable Orbit/Pan buttons, modifiers, wheel inversion, JSON exchange,
  and session persistence.
- Add `mesh.extrude_to_target` to the Rust command model and generated
  Python/MCP/reference surfaces, with planar-face validation, signed normal
  projection, and atomic refusal of invalid targets.
- Validate the integrated lanes with focused core/app tests, targeted Clippy,
  generator consistency, and the complete Python suite: **334 passed, 2
  skipped**. The full native app target passes **212/212** with 10 GPU tests
  ignored on this host; the verified Windows package is
  `artifacts/ezee-3d-roadmap-20261107-windows-x64-final.zip`.

## Chair inset/bevel, camera scale recovery, and wire parity — 2026-11-07

- Extend the chair modeling fixture with a raised inset seat and explicit
  rounded four-edge bevel, with Python/CLI/MCP/replay/save/render parity.
- Add session-local viewport clipping controls, adaptive scale-aware planes,
  clipping-aware picking, bounded zoom, and framing recovery.
- Align the Python/MCP propagation consumer with the actual Rust wire payload;
  Rust producer and 27-test Python parity evidence preserve all hard-false
  certification, publication, and mutation gates.
- Focused core chair evidence passes **1/1**, Rust wire evidence **1/1**, Python
  modeling/parity evidence **34/34**, and ezee-app camera evidence **6/6**;
  formatting, strict targeted Clippy, and the app package check pass.

## Bounded exact proofs, fixture volume checks, and proof-scope parity — 2026-11-06

- Add bounded exact integer evidence for adaptive predicate signs, an exact
  edge-plane root, and finite event intervals.
- Add an independent exact-coordinate fixture oracle for source volumes,
  Boolean operation identities, closed-edge incidence, replayed digests, and
  output feature witnesses.
- Add read-only Python/MCP proof-scope metadata distinguishing bounded fixture
  evidence from open general certification gates.
- Focused validation passes: exact proof **3/3**, fixture audit **2/2**, proof
  scope **3/3**, combined parity **12/12**, formatting, targeted strict Clippy,
  and Python compilation. Full Python passes **312 tests / 2 skips**.
  Publication and mutation remain disabled.

## Independent propagation proof, scene binding, and cross-surface fixture — 2026-11-06

- Add an independent raw-witness recomputation audit for propagation bounds,
  checking containment, monotonicity, operation paths, replay, and hard-false
  certification/publication/mutation.
- Bind the propagation envelope to Scene Apply preview and qualification guards,
  with deterministic drift refusal and stable unavailable-gate identities.
- Add a frozen JSON fixture proving Python/MCP byte-equivalent propagation
  metadata across the five intervals and unavailable proof gates.
- Focused validation passes: independent proof **2/2**, scene binding **2/2**,
  Python cross-surface **5/5**, formatting, targeted strict Clippy, and Python
  compilation. Full Python passes **309 tests / 2 skips**; broad Rust test and
  Clippy gates remain pending after host termination.

## Propagation envelope, output-envelope audit, and agent parity — 2026-11-06

- Add a diagnostic Rust propagation envelope combining classification,
  construction, stitching, volume, and represented-output intervals with
  checked outward accumulation and explicit missing proof reasons.
- Add an output-envelope audit for f64/f32 features, topology, separation,
  orientation, provenance, budgets, malformed inputs, and overflow across all
  Boolean operations.
- Expose the envelope through a strict read-only Python/MCP contract with
  unavailable gates and hard-false certification/publication/mutation.
- Focused validation passes: Rust envelope **2/2**, output audit **2/2**,
  Python contract **3/3**, formatting, workspace check, targeted strict
  Clippy, and Python compilation. Full Python passes **309 tests / 2 skips**;
  broad Rust test/Clippy gates remain pending after host termination.

## Classification/construction intervals and full Boolean qualification campaign — 2026-11-06

- Add operation-aware outward-rounded classification interval evidence with
  deterministic malformed and overflow refusal and hard-false certification,
  publication, and mutation state.
- Accumulate checked construction-error intervals across reused intersection
  events, preserving tolerance atomicity and the scalar compatibility witness.
- Add a full diagnostic campaign for all operations, contact classes, geometry
  families, animated dependencies, cancellation, replay, source immutability,
  and restrictive budgets.
- Focused validation passes: classification **2/2**, construction source
  **3/3**, construction integration **2/2**, campaign **5/5**, formatting,
  workspace check, and targeted strict Clippy. Broad Rust test/Clippy gates
  remain pending after diagnostic-free host termination.

## Scene qualification bridge, Python evidence contract, and publication-gate audit — 2026-11-06

- Bind the detailed Boolean evidence matrix to the diagnostic Scene Apply
  preview with digest and guard revalidation, sorted unavailable gates, and
  hard-false Apply/publication/mutation behavior.
- Add strict Python/MCP qualification evidence parity for predicate,
  construction, contact, and output domains, including complete-versus-qualified
  state and unavailable future gates.
- Audit all Boolean operations and all 16 Apply gate combinations; diagnostic
  evidence never becomes a mutation path.
- Focused validation passes: scene bridge **2/2**, Python contract **3/3**,
  publication audit **2/2**, formatting, locked workspace check, and strict
  all-target Clippy.
  Aggregate workspace tests remain pending after diagnostic-free host
  compilation termination.

## Python/MCP parity, qualification evidence, and sustained G7 resource campaign — 2026-11-06

- Integrate read-only Boolean modifier and Max/Blender/Maya dispatch parity into
  the Python package and MCP adapter through shared schemas and three discovery
  tools; execution, publication, and mutation remain disabled.
- Add a deterministic predicate/construction/contact/output evidence matrix with
  completion versus qualification state, sorted failures, and a stable digest.
- Add a sustained fixed-seed G7 campaign for repeated bounded cases, replay,
  restrictive resource budgets, cancellation precedence/retry, source
  immutability, and explicit caps.
- Focused validation passes: Python parity **5/5**, qualification evidence
  **2/2**, sustained resource campaign **4/4**, formatting, focused strict
  Clippy, and Python compilation. The complete Python suite passes **304
  tests with 2 skips**. Aggregate workspace testing remains pending under
  host compilation termination; publication and mutation remain disabled.

## Scene modifier binding, dispatch planning, and bounded G7 campaign — 2026-11-06

- Bind persisted Boolean modifiers to read-only scene previews with deterministic
  dependency/cache identities, frame invalidation, and transform/reference
  refusal.
- Add metadata-only human/agent dispatch planning for Max, Blender, and Maya
  aliases, hotkeys, and Preview/Apply/Reset/Cancel states.
- Add fixed-seed bounded G7 robustness evidence for extreme scales, malformed
  meshes, cancellation, geometry budgets, replay, panic capture, and source
  immutability.
- Focused checks pass: 3 scene-binding tests, 3 dispatch tests, and 4 G7
  tests; workspace check, strict all-target Clippy, and formatting pass.
  Publication and mutation remain disabled.

## Qualification matrix, persisted modifier schema, and Apply foundation — 2026-11-06

- Add a cross-layer Boolean qualification matrix for contact classes,
  construction intervals, all operations, output witnesses, source audits, and
  closed candidate/Apply gates.
- Add a persisted version-1 generalized Boolean modifier schema with schema-0
  migration, strict validation, and diagnostic-only unavailable status.
- Add an exported guarded Apply transaction foundation with staged allocator
  ranges, history/selection guards, deterministic plan identity, simulation,
  atomic clone-then-validate commit, and rollback tests.
- Focused checks pass: 3 matrix tests, 5 modifier tests, and 7 transaction
  tests. Publication and mutation remain disabled.

## Parallel G2/G3/G5 qualification lanes — 2026-11-06

- Add G2 boundary evidence for f32 extremes, near-coplanar slivers, and
  checked-accounting refusal.
- Add G3 surface fixtures for rotated, concave, nested, disconnected/contained,
  and invalid-winding Boolean cases.
- Add metadata-only shared human/agent command descriptors for bevel, extrude,
  loop, inset, transform, and Boolean preview, with proposed 3ds Max, Blender,
  and Maya shortcut profiles.
- Focused checks pass: 3 G2 tests, 5 G3 tests, 2 Rust interaction tests, and
  3 Python interaction tests. Frozen-source validation passes **841 Rust tests
  (zero failures, 15 ignored across 86 suites), 27 Python tests, formatting,
  locked workspace check, and strict all-target Clippy**. Evidence:
  `artifacts/validation-boolean-g2-g3-g5-20261106.json`. Publication and
  mutation remain disabled.


## Predicate intervals, modifier contract parity, and seeded qualification campaign — 2026-11-06

- Add a separately checked outward-rounded predicate-error interval witness
  with deterministic malformed and overflow refusal.
- Add versioned read-only `general_boolean` metadata parity across Rust, Python,
  and MCP, including dependency identity, future modifier/Apply schemas,
  candidate guards, unavailable gates, and false mutation effects.
- Add an independent seeded campaign for operation/scale cases, cache identity,
  cancellation, budget refusal, and Apply-plan tamper/replay behavior.
- Pass frozen-source validation: **831 Rust tests (zero failures, 15 ignored),
  27 Python tests, formatting, workspace check, and strict Clippy**. Evidence:
  `artifacts/validation-boolean-predicate-contract-campaign-retry-20261106.json`.


## Transitive dependency closure, output feature witnesses, and Apply lifecycle — 2026-11-06

- Add deterministic transitive dependency closure and duplicate-edge
  normalization to generalized Boolean preview/cache identity.
- Add f64/f32 vertex-face and edge-edge separation witnesses while retaining
  explicit false publication gates.
- Add a diagnostic-only `GeneralBooleanMeshApplyPlan` with source/candidate
  digest, allocator-range, geometry-budget, and deterministic replay guards.
- Pass frozen-source validation: **825 Rust tests (zero failures, 15 ignored),
  27 Python tests, formatting, workspace check, and strict Clippy**. Evidence:
  `artifacts/validation-boolean-transitive-apply-output-20261106.json`.


## Contact matrix, result invariants, preview cache, output orientation, and checkpoint budgets — 2026-11-05

- Add deterministic contact classification and shared-edge policy coverage for
  disjoint, transverse, coplanar-overlap, tangent/shared-vertex, and ambiguous
  cases.
- Add independent interval-aware volume and membership invariants for
  disconnected and nested-cavity Boolean results.
- Add a bounded session-only generalized Boolean preview cache keyed by canonical
  dependency edges, evaluated branches, transforms, operation, frame, and
  result limits; cache state remains outside serialization and digests.
- Add f64/f32 self-intersection completion flags, a scale-aware outward-rounded
  binary32 orientation interval, and unresolved/reversed winding refusal.
- Add an opt-in deterministic owned-checkpoint budget with stable exhaustion
  diagnostics while retaining cooperative cancellation semantics.
- Pass frozen-source validation: **821 Rust tests (zero failures, 15 ignored),
  27 Python tests, formatting, workspace check, and strict Clippy**. Evidence:
  `artifacts/validation-boolean-contact-invariants-cancellation-v2-20261105.json`.

## Classification/output intervals and candidate publication planning — 2026-11-05

- Add outward-rounded classification uncertainty intervals and conservative
  near-surface rejection.
- Add f64/f32 triangle-altitude interval evidence with deterministic malformed
  and overflow refusal.
- Add a fresh-audit candidate publication plan binding source digests,
  allocator watermark, planned ID range, and geometry budget while refusing
  publication until qualification gates pass.
- Pass 810 Rust tests (zero failures, 15 ignored), 27 Python tests, formatting,
  workspace check, and strict Clippy. Evidence:
  `artifacts/validation-boolean-qualification-intervals-20261105.json`.

## Output-feature intervals, Apply guards, and mutation readiness — 2026-11-05

- Add outward-rounded vertex-separation intervals across f64/f32 output
  feature scans with explicit audit bounds and overflow refusal.
- Add disposable transactional Apply guard snapshots for revision, digests,
  source meshes, and allocator watermarks; publication remains refused.
- Extend sync/async/MCP Apply preflight with expected-digest and explicit
  mutation-readiness guards while keeping dry-run and mutation effects false.
- Pass 807 Rust tests (zero failures, 15 ignored), 27 Python tests, formatting,
  workspace check, and strict Clippy. Evidence:
  `artifacts/validation-boolean-feature-apply-20261105.json`.

## Event intervals, modifier boundary, and Apply preflight — 2026-11-05

- Add outward-rounded construction-error intervals to Boolean events and
  combine them during same-key reuse with input roundoff.
- Add an internal diagnostic-only modifier boundary with explicit unavailable
  qualification gates and no publication or mutation path.
- Add dry-run-only, revision-guarded Apply preflight across sync, async, and
  MCP clients with explicit unavailable gate reasons.
- Pass 804 Rust tests (zero failures, 15 ignored), 27 Python tests, formatting,
  workspace check, and strict Clippy. Evidence:
  `artifacts/validation-boolean-workflow-preflight-20261105.json`.

## Shell-volume intervals, scene cache invalidation, and capability gates — 2026-11-05

- Propagate shell volume/error witnesses through checked outward-rounded
  intervals and reject invalid or overflowing shell evidence.
- Add preview invalidation coverage for frame, transform animation, base
  transforms, modifier branches, and canonical dependency edges.
- Expose required future gates and explicit unavailable modifier/Apply states
  in sync, async, and MCP Boolean contract metadata.
- Validate 801 Rust tests (zero failures, 15 ignored), 25 Python tests,
  formatting, workspace check, and strict Clippy. Evidence:
  `artifacts/validation-boolean-cache-qualification-20261105.json`.

## Propagated intervals, dependency graph, and agent contract metadata — 2026-11-04

- Replace scalar propagated-error aggregation with outward-rounded
  finite-neighbor interval arithmetic and focused enclosure/overflow tests.
- Add canonical read-only scene dependency traces with deterministic missing
  object and direct/indirect cycle diagnostics.
- Add metadata-only synchronous/asynchronous Python and MCP Boolean preview
  contract surfaces with explicit false qualification and mutation flags.
- Pass frozen-source validation: 799 Rust tests (zero failures, 15 ignored),
  25 Python tests, formatting, workspace check, and strict Clippy. Evidence:
  `artifacts/validation-boolean-dependency-contract-20261104.json`.

## Transform-aware preview, propagated-error witness, and async agent parity — 2026-11-04

- Transform generalized Boolean preview operands into target-local space with
  finite/nonsingular sampled-transform validation and transform-aware cache
  keys; keep the boundary read-only and diagnostic-only.
- Record bounded classification, stitching, and aggregate propagated-error
  witnesses while leaving publication certification false.
- Add asynchronous Python preview parity and validate the integrated
  three-lane slice with 798 Rust tests (zero failures, 15 ignored) and 23
  Python tests; formatting, workspace check, and strict Clippy pass.
- Record evidence in `artifacts/validation-boolean-transform-error-20261104.json`.

## Numerical witness, scene preview, and agent preflight — 2026-11-04

- Add finite-neighbor binary32 round-trip interval evidence for zero, subnormal,
  normal, and maximum-finite coordinates without claiming full propagation.
- Add read-only scene dependency preview across two evaluated object branches,
  with deterministic dependency keys and no scene mutation or ID allocation.
- Add Python/MCP `boolean_preview` diagnostics with revision/digest guards and
  explicit false qualification flags.
- Validate 795 Rust tests and 16 Python tests with zero failures; formatting,
  workspace check, and strict all-target Clippy pass.

## Cooperative Boolean cancellation — 2026-11-04

- Thread a shared cancellation token through the bounded source, solid,
  intersection, fragment, result, output, candidate, mesh, UV, and half-edge
  paths, with final publication checkpoints and unchanged no-token wrappers.
- Add deterministic private and public coverage for cancellation, byte identity,
  source/allocator immutability, nested equality, retry behavior, and invalid
  diagnostics.
- Central validation passes 791 Rust tests with zero failures and 15 ignored;
  formatting, workspace check, and strict all-target Clippy pass.
- Keep cancellation cooperative: no hard latency/RSS claim, and all geometry,
  propagated-error, scene modifier, and public Boolean gates remain open.

## Represented Boolean output and disposable meshes — 2026-11-04

- Audit both represented f64 and rounded f32 Boolean surfaces, including
  topology/fans, intersections, feature separation, finite round trips, and
  triangle orientation. Rebuild fresh results to reject provenance tampering.
- Add exact symbolic shared-contact separating-plane proofs to source/output
  audits, preserving folded-adjacency and overlap rejection.
- Construct disposable editable f32 candidates with checked target-local ID
  capacity, per-corner UV/material provenance, cleared normals, and fresh
  rounded Mesh/solid validation. Sources and allocator watermarks stay immutable.
- Add 11 independent output oracle tests and 5 candidate allocation, budget,
  cancellation, storage, and fresh-process replay tests, plus 5 adversarial
  output regressions and private exact-contact/output controls.
- Pass frozen-source workspace integration: 761 Rust tests, zero failures,
  15 ignored across 81 suites; formatting, compilation, and strict Clippy pass.
- Keep full output certification false and G3 open for rigorous intervals,
  complete numerical scope, responsive cancellation, scene/modifier lifecycle,
  and public human/agent integration.

## Disposable Boolean result prototype — 2026-11-04

- Add immutable f64 union/intersection/difference diagnostics from fresh
  qualified sources and fragment ledgers, retaining source/event identity,
  classification decisions, material lineage, and reversed difference UVs.
- Check closed edge/fan topology, shell nesting/orientation, and represented
  volume with determinant cancellation bounds and preallocation limits.
- Add 5 focused result tests, 2 private sample regressions, 11 independent
  oracle tests, and 5 adversarial tests; extend fragment process replay,
  insertion permutations, and affine/extreme-scale coverage.
- Guard samples with expanded triangle bounds and supporting-plane proximity,
  tighter Gram conditioning, and projection/distance roundoff allowances.
- Pass frozen-source integration: 736 Rust tests, zero failures, 15 ignored
  across 78 suites; formatting, workspace checks, and strict Clippy pass.
- Keep output qualification false and G3 open. No general Boolean scene
  command, modifier, binary32 Mesh conversion, or ID allocation is enabled.

## Constrained Boolean fragment slice — 2026-11-04

- Add immutable diagnostic triangle fragments with pinned Spade 2.15.0 CDT,
  normalized barycentric frames, symbolic event reuse, shared-edge propagation,
  source UV/material provenance, coverage/constraint checks, and atomic limits.
- Preserve both sides of closed cut loops, including disconnected and nested
  loops; leave solid membership and stitching to G3.
- Correct support-authorized local edge collinearity and bound combined event,
  frame, and arithmetic error by `tau/8` without replacing canonical 3D points.
- Add 6 focused API tests, 4 independent production oracles, 7 integer controls,
  5 adversarial tests, 2 private regressions, and 2 independent fan-diagonal
  event tests. Retain dependency notices and the triangulation decision.
- Pass full integration: 710 Rust tests, zero failures, 15 ignored across
  73 suites; strict workspace Clippy, formatting, and compilation checks pass.
- Verify release compilation, generated APIs, and release-backed Python:
  286 cases / 284 passed / 2 opt-in skips. Current-source regression smoke
  passes 512 cases / 2,048 evaluations with zero findings; it does not exercise
  fragment construction or qualify sustained fuzzing.
- Keep complete G0/G1/G2 qualification, cancellation, binary32 output, general
  CSG, scene-aware modifiers, human/agent surfaces, and release gates open.

## General Boolean qualification slice — 2026-11-04

- Add deterministic X-sweep broad-phase candidates with exact primitive-test
  and candidate caps, preserving the independent Cartesian candidate oracle.
- Add bounded source-shell qualification with exact-predicate containment,
  signed-volume bounds, nested cavity/island winding, and explicit limits.
- Add a guarded transverse event ledger with symbolic source supports,
  canonical endpoint reuse, barycentric/UV provenance, finite construction
  guards, and explicit contact rejection. No Boolean mesh or public command is
  exposed.
- Add independent oblique endpoint, vertex-contact, concave, and genus-one
  through-hole fixtures. Focused event suites pass 6/6 and 2/2; the source
  qualification suite remains 11/11 plus four nonconvex/genus source tests.
- Keep constrained triangulation, binary32 output qualification, fragment
  splitting, stitching, general CSG, modifier lifecycle, and release gates open.
- Integrated verification: 684 Rust tests pass, 15 ignored; strict workspace
  Clippy, formatting, release compilation, and generated API checks pass.
  Release-backed Python passes 286 cases with 2 opt-in skips. Current-source
  four-family smoke passes 512 cases / 2,048 evaluations with zero findings.

## Source surface audit and native observation binding — 2026-11-04

- Add an opt-in bounded source surface audit with attributed source identity,
  prescribed shared-contact checks, report/reject policies, and independent
  pair/candidate/finding limits. Adjacent overlap and distant shell crossings
  have independent regression fixtures; findings never silently truncate.
- Extend seeded Boolean diagnostics with original/rotated source audits and
  storage-reordering witnesses.
- Add read-only observer-template generation and exact finalized-session/raw
  report bindings for native semantic annotation. All generated rows remain
  unobserved until an external observer supplies visible results.
- Validation: 651 Rust tests pass, 15 ignored; strict Clippy and formatting
  pass; 61 mocked native-recorder and 36 runner/verifier tests pass.
- Release-backed Python: 286 cases / 284 passed / 2 opt-in skips; release
  compilation and generated API checks pass. The current-source four-family
  bounded campaign passes 96,512 scheduled cases / 386,048 evaluations, with
  every replay verified and zero findings.
- General CSG, full source/shell qualification, native/reader acceptance, and
  public-alpha gates remain open.

## General Boolean groundwork and resumable native sessions — 2026-11-04

- Add a deterministic Rust-only general Boolean source/pair diagnostic ledger
  with source attributes, adaptive orientation signs, guarded cut intervals,
  and checked work limits. Global self-intersection qualification, splitting,
  stitching, general CSG commands, and a Boolean modifier remain open.
- Add independent predicate-contract tests and original/rotated diagnostic
  ledger witnesses to seeded Boolean-pair campaigns.
- Add native recorder create/append/finalize sessions with stable target/source
  identity, global event numbering, optimistic chunk guards, exclusive writers,
  and immutable hash-linked checkpoints. Interrupted/failed traces cannot be
  resumed or promoted into semantic acceptance.
- Add read-only terminal robustness evidence verification with checksum/scope
  guards and an explicit distinction between historical and current candidates.
- Integrated checks: 648 Rust tests pass, 15 ignored; exact release-backed
  Python discovery passes 277 cases with 2 opt-in skips; 36 runner/verifier
  guards pass. Strict Clippy, formatting, release build, generated API, and a
  current-candidate four-family smoke (512 cases / 2,048 evaluations) pass.

## Intersecting box Booleans and acceptance tooling — 2026-11-04

- Add union, intersection, and ordered difference for verified axis-aligned
  boxes, including nested cavities and disconnected results. Output carries
  deterministic IDs, source-face provenance, interpolated UVs, and explicit
  corner-normal clearing. General arbitrary-mesh CSG remains open.
- Expose `mesh.boolean_boxes` through scene transactions, generated Python,
  CLI, and MCP. Add native Box union/intersection/difference operations with
  disposable previews and undo/redo. Ship a comparison and source-box example.
- Harden native semantic annotations against reused/out-of-order events,
  incomplete traces, stale statuses, and missing desktop/process evidence;
  32 focused tests pass. Real Windows workflow acceptance remains open.
- Add four-family seeded robustness campaigns with deterministic process
  replay, candidate identity, timeout/memory observations, and checkpointed
  failure evidence. Sustained fuzz/sanitizer qualification remains open.
- Workspace validation: 637 Rust tests passed, 15 ignored; Python discovery:
  257 cases, 255 passed and 2 opt-in skips. Strict Clippy, formatting, and
  generated API verification pass.

## V15 state-hash and validation provenance — 2026-11-01

- Reuse exact typed state hashes when the revision, public root metadata, and
  allocator watermarks are unchanged. The cache preserves the existing journal
  hash bytes and invalidates on mutation, undo, redo, rollback, and clone
  branches.
- Require successful full mesh validation before the disposable component
  transform may use affected-face position validation. Imported scenes,
  malformed retained UVs, unrelated invalid objects, and restored history stay
  on the safe full-validation path; the public Object API remains atomic.
- Add five validation-contract tests and state-digest parity tests covering
  signed zero, replay, history, rollback, dry-run, preview, and edge/face
  transforms.
- Workspace validation passes **594 tests / 0 failed / 13 ignored**; strict
  formatting and Clippy pass. Exact-release Python validation passes **232
  tests / 1 opt-in native skip**.
- The instrumented release dense fixture records **142.9664 ms → 120.9598 ms**
  (descriptive comparison) for the committed transform; ordinary release
  median is **125.7964 ms**. Correctness preservation passes, and the 100 ms
  target remains open. Native input, screen-reader, FPS, support, and
  public-alpha gates remain open.

## V14 responsive-edit and native-acceptance preparation — 2026-10-31

- Add affected-face geometry validation for disposable Scene component-transform
  candidates. The public Object transform path keeps full validation and atomic
  rollback; topology, IDs, UVs, and corner attributes remain protected by the
  candidate ownership boundary.
- Add release-bound dense evidence at
  `artifacts/single-dense-mesh-v14-partial-validation-comparison-20261031.json`:
  committed transform **349.2560 ms → 145.1838 ms** (58.4305% descriptive
  reduction), with all recorded preservation checks passing. The 100 ms target
  remains open.
- Add modifier-stack accessibility context, named Mirror axis choices, and a
  visible-focus regression in the native app.
- Add the V14 native/human/agent acceptance evidence template. Real OS input,
  screen-reader, expert, FPS, support, and public-alpha gates remain open.

## V13 source integration — 2026-10-31

- Replace repeated validation scans with pass-local position and directed-edge
  maps, component/corner membership sets, a shared vertex-fan visited array,
  compact incident counts, and a max-ID allocator check. No persistent cache or
  schema change is introduced. Source-order diagnostics, lowest-invalid-vertex
  selection, and directed-edge error text remain stable.
- Add two `validation_index` regressions covering near-`u64::MAX` allocator IDs
  and sparse/reversed vertex-fan plus directed-edge diagnostics; the suite now
  contains eight cases.
- Give each loopback client an RAII event-subscription/writer-thread guard for
  cleanup on malformed UTF-8, disconnect, and write failure. Two real loopback
  tests cover cleanup and two-client draft/dialog guards, dry runs, stale
  revisions, rediscovery, commit, undo/redo, and command-log replay.
- Name outliner visibility, shape name/weight/actions/component/interpolation
  controls, and material-dropdown focus outlines. Focused shape `ArrowUp`
  retains focus after normal warmup.

Final V13 validation passes **586 Rust tests / 0 failed / 13 ignored**, including
**195 native-app tests / 10 ignored**. The workspace log is
`artifacts/rust-v13-final-workspace-20261031.log` (SHA-256
`f5689d4739ba5cccddd1f75de7409c6af74c3790f66afa7824463ae07f54c4b3`); strict
Clippy passes with log SHA-256
`c97aa59bc37fdd14634d11c1a138d950a5048cb4fa188f054e2123d0cb0b9170`, and
formatting passes. Exact-release Python validation records **228 cases: 227
passed / 1 opt-in native skipped**; its log SHA-256 is
`afd8f75a9c7bcacb0aa3fa9f1633337bbd228fcd48616ef688d8435f93b35e6e`.
Release CLI SHA-256 is
`71dcf5103e595ced3a2e58ed8e6b3d4ec97093de0f20e4622754c6477240da20`; app
SHA-256 is
`96b2d0913938cb5594826b18c4b12c484c301b0ff8bd643808543e7c276872f6`.

The release-bound dense validation-index comparison records command
**343.1921 ms → 338.5902 ms** (**1.3409% descriptive reduction**) and undo
**534.8 ms → 531.2498 ms**, with topology, selection, digest, undo, and
save/reopen checks preserved. Reports are
`artifacts/dense-validation-index-before-v13-20261031.json` (SHA-256
`0e2c69db41ab05a3c8d50ccbc419f42329efe2cea17ba8c84e53f14cdb3e840b`) and
`artifacts/dense-validation-index-after-v13-20261031.json` (SHA-256
`852248f76b3636124ea2a179d76d740381585a151d9ca2366c9f7d44424cd8fd`), using
candidate executable SHA-256
`b2bfe472ca2f500dacf45a24dcdcf5295c072cb0c179835f9f5cb02e8fb4da9e`.
This is one dense fixture; it does not close the 100 ms edit gate. The isolated
validation stage varies **214.9738 ms → 218.6811 ms**, a small descriptive
increase; no isolated validation speedup is claimed.

The V12-to-V13 headless comparison keeps compatible configuration and exact
normalized contract equality. Its comparison SHA-256 is
`9f99c8a15a682a21fd4998d3938cf18b0c3f31f42ee5365ecf0c7269568c3b0a`; the
V13 report SHA-256 is
`1987ff43e808563c292b19192a99e096e7d07c505c688c130b2ec94042e4d6d3`, using
CLI SHA-256 above and harness `62fe3575999470f4cd6d89332d86eb0027d932e818967d2f442b69c7632f80d5`.
V13 medians are lifecycle **6.5291 ms**, dense build **1020.5972 ms**, source
summary **99.7441 ms**, viewport **235.9000 ms**, bounded snapshot **121.8975 ms**,
Bevel add **1023.7125 ms**, evaluation **0.8516 ms**, Save **828.4144 ms**, and
small render **31.1681 ms**. Headline source/viewport/snapshot reductions are
approximately 43–49% against V12; all wall-clock ratios are descriptive and
headless-only.

Exact-app native-v2 reports bind app SHA-256 above. Empty-scene startup is
**705.7920 ms** (`artifacts/native-performance-v13-empty-20261031.json`, SHA-256
`da688b2d7a3977b426fd86da6bc3a9b86a746832784fed69a5b366cfaba6881`) and
(default-cube) startup is **851.0122 ms**
(`artifacts/native-performance-v13-default-20261031.json`, SHA-256
`09c411a07b88265ac2a7bea0a2bb176dd2c97f01c7e884eb8dfed978275626d1`). The
default report records dense cold **1023.9111 ms**, warm **36.0632 ms**, orbit
**34.0861 ms**, numeric preview **246.7829 ms**, Apply **807.3992 ms**, Save
**1102.8627 ms**, and small render **28.4010 ms**; all five preservation checks
pass. These are scripted timings and exclude OS input, presentation FPS,
reader acceptance, and cache qualification.

The intended package is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Native input, reader/expert,
FPS, qualified responsiveness/startup, support/publication, Boolean, sustained
fuzzing, and public-alpha gates remain open. The pre-change capture retry sent
zero keyboard/pointer packets and remains historical failed evidence.

Final V13 package verification passed for `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Fresh extraction authority is
`artifacts/verify alpha responsive-v13-verified 20261031/verification.json`. The earlier v13-final archive is preserved as an intermediate historical package.
The verification matched the packaged CLI/app binary hashes, schema 21, registry
(92 commands, 51 native actions, 143 entries), packaged Python workflow, sample
assets, launchers, and human-guide documentation. Public-alpha acceptance is
still false: native OS input, NVDA/Narrator and expert review, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit target, save
responsiveness, support/publication policy, Boolean coverage, and sustained
fuzzing remain open.

## V12 source integration — 2026-10-31

- Let disposable Scene candidates own component-transform rollback, avoiding a
  second mesh/shape-key clone while the public Object wrapper stays atomic and
  full validation remains. Build shape-target membership indexing only when
  authored target vertices exist.
- Add Import/Diagnostics cancellation and live feedback; Primitive/Operation
  current/previous-pass focus ownership, popup-first Escape, named radio
  focus, and stable live feedback; and a parent shortcut guard for these
  dialogs/popups. Direct **8 primitive / 38 operation** cases pass. Eligible
  Background opener return is covered; generic current-pass validation and
  real reader/input acceptance remain open.
- Validate benchmark inventory/statistics/geometry/acceptance boundaries and
  exact binary/harness identities. Add three seeded topology/rollback tests
  covering 288 mixed edit attempts, 72 allocator-exhaustion cases, and 48 failed
  batches. Boolean and sustained fuzzing remain open.
- The ordinary-release component fixture records **401.5758 ms → 343.2042 ms**
  with preserved contracts, a descriptive **14.54%** reduction; the 100 ms gate
  remains open. Current headless contracts are equal. Exact-app scripted
  empty/default startup is **795.7039 ms / 803.7071 ms**, with all five native
  preservation checks passing.

Final validation passes **581 Rust tests / 13 ignored**, including **192
native-app / 10 ignored**, and exact-release Python **228 cases: 227 passed /
1 opt-in native skipped**. Formatting, strict Clippy, generated references,
and release compilation pass. The earlier 572 Rust / 227 Python parallel
baseline used default-debug Python selection and does not establish
exact-release coverage. [Progress](docs/PROGRESS.md#v12-source-integration--2026-10-31)
records exact hashes/reports and the V12 package's external extraction
authority; extraction success is not preclaimed. V11b remains immutable.
Native-input, reader/expert, FPS, qualified responsiveness/startup, support,
and public publication gates remain open.

## V11b source integration — 2026-10-31

- Release the command palette's transient focus when the palette closes, before
  another dialog captures it, fixing F3 → Create → Cancel; add one focused regression.
- Combine unchanged core/CLI V11 tests with the final app run: **562 passed /
  13 ignored**, including **177 final-app / 10 ignored**. Python remains
  **216 cases: 215 passed / 1 opt-in native skipped**. Final formatting,
  Clippy, generated references, and release compilation pass.

[Progress](docs/PROGRESS.md#v11b-source-integration--2026-10-31) records final
hashes, native-v2 timings, package identity, and external extraction authority.
The new focus regression does not establish broader native-focus or reader
acceptance. V11 below retains historical evidence for its own app binary.

## V11 source integration — 2026-10-31

- Add explicit primitive Cancel/Escape behavior, initial name focus, and return
  focus after cancellation or successful creation.
- Expose modeling preview and commit errors as stable AccessKit alert regions
  without moving keyboard focus.
- Add an opt-in pristine empty-scene startup probe and benchmark schema v2;
  ordinary launches retain the default cube.
- Add generated topology invariant and rollback coverage across the shipped
  edit operations, including sparse IDs and mixed modeling sequences.

Final V11 validation passes **561 Rust tests / 13 ignored**, including
**176 native-app tests / 10 ignored**, and **216 Python cases: 215 passed /
1 opt-in native skipped**. Formatting, strict Clippy, generated references, and
release compilation pass. The benchmark-v2 empty/default native reports record
**634.8398 ms / 659.6163 ms** startup; all five preservation checks pass.
[Progress](docs/PROGRESS.md#v11-source-integration--2026-10-31) is the central
exact-hash, measurement, and package record. Its external fresh-extraction
record is authoritative; this source record does not preclaim the result.
Native-input, reader, FPS, and qualified performance gates remain open. V10
and earlier sections retain their historical build evidence.

## V10 source integration — 2026-10-31

- Transfer the validated transform transaction's disposable canonical digest
  cache instead of cloning and dropping it. Shared scene clones retain
  isolation. Ordinary release dense transform median is **376.7154 ms** versus
  **560.3352 ms** for the preserved v9b rerun, a descriptive **32.77%** reduction;
  the 100 ms target remains open.
- Publish global command/document feedback as a stable, polite, atomic
  AccessKit status region without moving keyboard focus.
- Preserve `--key` / `--click` flag order in the native-input recorder, retain
  per-event PID/window evidence atomically, and stop after dispatch or target
  failures. Dispatch still cannot establish semantic acceptance.

Final-source validation passes **551 Rust tests / 13 ignored**, including
**171 native-app tests / 10 ignored**; formatting and strict Clippy pass.
The final-release CLI passes **213 Python cases: 212 passed / 1 opt-in native
skipped**; generated references and release compilation pass. Exact-release
native medians are object Apply **810.2791 ms**, Save **1,132.5348 ms**, and
numeric preview **200.2189 ms**. Headless contracts remain equal; these
scripted measurements do not close the responsiveness or native acceptance gates.
Focused validation passes 22 core cases, 13 input-helper cases, and two status
cases. [Progress](docs/PROGRESS.md#v10-source-integration--2026-10-31) records
the v10 package and final integration evidence. The unsuccessful v9b capture
retry is `artifacts/native-cua-attempt-v9b-20261031.json`; no OS key or click
was sent and OS-input/screen-reader gates remain open.

## Historical v9b development build — 2026-10-31

V9b retains the narrow TransformComponents validation fast path and exact-byte
atomic save contract, with a bounded 64 KiB save buffer. Package verification
now checks archive/manifest integrity and exact binary identity through three
additional Python regressions; the archive's own checksum stays in its external
`.zip.sha256` sidecar.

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

The matched six-repeat save investigation keeps bytes equal across all four
variants. Total medians are Vec 890.56 ms, 8 KiB 934.98 ms, 64 KiB 861.03 ms,
and 1 MiB 872.80 ms. Variable disk synchronization and slower end-to-end Save
measurements mean no save speedup or alpha latency pass is claimed. Reports are
`artifacts/save-perf-investigation-20261031.json` and adjacent metadata.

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

OS-input, accessibility, expert-review, 100 ms edit, support-policy, and
publication gates remain open.

## Historical verified v9 evidence — 2026-10-31

V9 adds a narrowly scoped TransformComponents validation fast path and buffered
atomic JSON saves. The component kernel validates the changed mesh once; the
scene-wide validator still runs all cross-object and contract checks, while
plain transforms, topology edits, and multi-command batches retain full mesh
validation. Exact-byte save coverage, digest-contract coverage, command-log
coverage, and component-transform coverage pass.

The verified development package is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v9-20261031.zip`, with its archive
checksum in the adjacent `.zip.sha256` and binary hashes in `BUILD_INFO.json`.
Packaged CLI SHA-256 is `8d39674e778a757129903dd54ac71abc992db68f5966b8b7e6807d1aa9ef4230`;
app SHA-256 is `7d803b68db6f6556a7b4b946cc0cac275aedb974e32313922b519ab17dbaecf4`.
Fresh verification is `artifacts/verify alpha responsive-v9 20261031/verification.json`.
The Python suite ran 204 cases: 203 passed and one opt-in native case skipped.
The OS-input helper adds guarded client-coordinate clicks and passes seven
focused cases; input delivery attempts remain separate from workflow acceptance.
Native v9 cold completion is 1,017.4742
ms (one sample); medians are warm 35.9706 ms, orbit 35.0438 ms, preview 226.5616 ms, Apply 1,128.2191 ms,
Save stage 998.1142 ms, and render 39.4547 ms. Headless before/after contracts
remain equal at `3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
The 100 ms edit, OS-input, accessibility, expert-review, hardware-policy, and
publication gates remain open.

Raw v9 reports are `artifacts/native-performance-v9-20261030.json` (native run
on 2026-10-31; filename retained),
`artifacts/alpha-performance-after-v9-20261030.json`, and
`artifacts/alpha-performance-comparison-v9-20261030.json`.

## Historical v8 evidence — 2026-10-30

V8 adds lazy Properties component inventories, borrowed viewport-material
matching, guarded selection-set pruning, and a single-object digest patch.
Historical raw reports are `artifacts/native-performance-v8-20261030.json`,
`artifacts/alpha-performance-after-v8-20261030.json`, and
`artifacts/alpha-performance-comparison-v8-20261030.json`. V8c extraction is
`artifacts/verify alpha responsive-v8c 20261030/verification.json`; binary hashes
are distinct from v9. V8 validation passed 547 Rust workspace tests / 13 ignored,
including 169 native-app tests / 10 ignored, and Python ran 201 cases: 200 passed
and one opt-in native case skipped. Public-alpha gates remained open.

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

## Historical development packages

- Packaged and freshly verified v6d, retaining the same binaries and v6
  performance measurements. The prior package is
  `ezee-3d-0.1.0-dev-alpha-responsive-v6-20261029` (archive SHA-256
  `c974655e39860b33fb73ceb3d0016f454cc7db00486d867b51154d93ebc97248`). That historical package is:
  `ezee-3d-0.1.0-dev-alpha-responsive-v6d-20261029`, 29,605,412 bytes, archive
  SHA-256 `f30b74bf98865c4cb84ae2367350c162a92ea92e6cc264973520c9140a8ff530`;
  CLI SHA-256 `1b3cab1d7073eddeac8762f206399be7286f9a35e2cae5efbfcc77ea3162a62a`;
  app SHA-256 `84ad4e1b06affeb251753cc0667cb920dd4eb2d0d771a0d8e516bc67a8dfd987`.
  Fresh verification is `artifacts/verify alpha responsive-v6d 20261029/verification.json`
  and records `public_alpha_gates_complete: false`. All performance, native-input,
  screen-reader, expert-review, support, and publication gates remain open.
  V6d bundles the latest `tools/verify_native_os_input.py` helper; dispatch
  evidence remains separate from observed workflow acceptance. Historical
  packages remain `ezee-3d-0.1.0-dev-alpha-responsive-v6b-20261029` and
  `ezee-3d-0.1.0-dev-alpha-responsive-v6c-20261029`.

- V6 performance records `artifacts/alpha-performance-after-v6-20261029.json`,
  `artifacts/alpha-performance-comparison-v6-20261029.json`, and
  `artifacts/single-dense-mesh-transform-opt-20261029.json` retain
  `contract_equal: true`. Headless medians are 180.444 ms source summary,
  413.073 ms viewport summary, 201.466 ms bounded snapshot, 1,114.472 ms Bevel
  add, 728.174 ms save, and 36.875 ms render startup/completion. The committed
  103,041-vertex transform median is 1,082.56 ms, with apply 220.22 ms,
  validation 198.41 ms, post-content digest 456.65 ms, and undo 512.11 ms.
  The 100 ms common-edit target remains open. V5b/v5 remain prior packages;
  v4 remains the earlier responsive baseline.

- Expanded AccessKit action names and visible focus outlines to properties,
  outliner visibility/selection, component/tool actions, framing/projection/named
  views, and viewport controls. The new
  `properties_and_viewport_action_controls_publish_names_and_focus` regression
  passes. Central validation passed 521 workspace tests (13 ignored), 154
  native-app tests (10 ignored), formatting, strict Clippy, release build, and
  generated-reference checks. Python ran 186 cases: 185 passed and one opt-in
  native case skipped. Native Windows and NVDA/Narrator acceptance remain open.

- Previous packaged and freshly verified v5b responsive development build
  `ezee-3d-0.1.0-dev-alpha-responsive-v5b-20261029` (archive SHA-256
  `7395fc2428be4015335864e1179956201407c90ac72c07edbe9fb2edeb95474b`,
  29,600,656 bytes; CLI SHA-256
  `e6e0684d49a610f6b1a0f9e10180c7477ef9c3b508b1a86d0e74904765b1e521`, app
  SHA-256 `f37f1e522395ba1b860f05a314746cf9b23a2d92e6fa03c66799260b2b7e9487`).
  Fresh extraction is recorded at
  `artifacts/verify alpha responsive-v5b 20261029/verification.json`; schema 21,
  the 92-command/51-action registry, snapshot parity, guide, native smoke,
  and packaged v5 performance evidence pass. The verification reports
  `public_alpha_gates_complete: false`; the 100 ms edit, native input,
  screen-reader, expert-review, and support/publication gates remain open.

- The packaged v5 source-state performance evidence from the digest-cache
  optimization. `artifacts/alpha-performance-after-v5-20261029.json` and
  `artifacts/alpha-performance-comparison-v5-20261029.json` report
  `contract_equal: true` and equal normalized contracts
  (`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`)
  with medians of 175.325 ms source summary, 393.069 ms viewport summary,
  407.955 ms bounded snapshot, 1,049.180 ms Bevel add, 956.639 ms dense save,
  and 26.645 ms render startup/completion. The companion
  `artifacts/single-dense-mesh-digest-cache-opt-20261029.json` records a
  1,227.48 ms committed 103,041-vertex transform median, down from the v4
  2,509.47 ms stage record. The 100 ms edit gate remains open; these records
  are packaged and verified in the v5 archive above.

- Added the conservative `tools/verify_native_os_input.py` helper and
  `docs/NATIVE_OS_INPUT.md`. The helper records interactive-desktop preflight and
  foreground-checked `SendInput` attempts without claiming semantic acceptance;
  `python/tests/test_native_os_input_tool.py` adds two regression tests covering
  the no-dispatch preflight and non-foreground open-gate behavior. Real Windows
  workflow, screen-reader, and expert-review gates remain open.

- Previous packaged and fresh-verified v4 responsive development build
  `ezee-3d-0.1.0-dev-alpha-responsive-v4-20261029` (archive SHA-256
  `733acd9f5480b6cb2cc3f8d3182e8d9bba4c290bf912aaa3f4fbdded86c00302`,
  29,557,009 bytes; CLI SHA-256
  `02e22e7bdbe8b8607ea46e95b5d8eea20d5354010767a185f1128cdeb24351b3`, app
  SHA-256 `cd18f3c0b33fe31313910fac8a646d7ed1e7ce523aa691c50d21e4cd3326fd4b`).
  Fresh extraction verifies v4 performance/native viewport evidence, stage
  diagnostics, SDK/CLI snapshot parity, native snapshot state preservation,
  guide launch, and support/accessibility docs. The 100 ms edit, native input,
  screen-reader, expert-review, and public-alpha gates remain open.

- The previous v4 source-state responsive measurements include
  `ezee-3d-0.1.0-dev-alpha-responsive-v4-20261029`, identified by CLI SHA-256
  `02e22e7bdbe8b8607ea46e95b5d8eea20d5354010767a185f1128cdeb24351b3` and
  native app SHA-256
  `cd18f3c0b33fe31313910fac8a646d7ed1e7ce523aa691c50d21e4cd3326fd4b`.
  V4 headless medians are 900.44 ms source summary, 1,127.27 ms viewport
  summary, 907.01 ms bounded snapshot, 1,917.69 ms Bevel add, 1,571.33 ms
  dense save, and 28.44 ms render startup/completion. The transaction-stage
  diagnostic records a 2,509.47 ms committed transform median. The previous v4 source state is retained as the prior responsive baseline; the 100 ms edit, native
  input/accessibility, expert-review, and public-alpha gates remain open.

- Packaged and fresh-verified the responsive development build
  `ezee-3d-0.1.0-dev-alpha-responsive-20261029` (archive SHA-256
  `f2fcd172bbdb81aaca4834f2a902263579cd9bbda7938431d6b74a5f0ff873a7`,
  packaged CLI SHA-256
  `6d76ab12bd05026cc2544bce929e1e90522c398ccc02a32bfa1fe5a6d304a3e9`).
  Fresh extraction verifies the v3b evidence, SDK/CLI snapshot parity, native
  snapshot state preservation, guide launcher, and support/accessibility docs.
  The 100 ms edit, native input/accessibility, expert-review, and public-alpha
  gates remain open.

- The v3b responsive source-state measurements used CLI SHA-256
  `6d76ab12bd05026cc2544bce929e1e90522c398ccc02a32bfa1fe5a6d304a3e9`.
  The v3b evidence improves dense source summary to 924.72 ms, viewport summary
  to 1,156.11 ms, bounded snapshot to 921.83 ms, Bevel mutation to 2,121.01 ms,
  and the primary 103,041-vertex committed transform to 2,390.23 ms. A noisy
  repeat measured 2,571.43 ms. The v3b package is retained as the prior
  responsive baseline. The 100 ms edit, native input/accessibility,
  expert-review, and public-alpha gates remain open.

- Packaged and fresh-verified the optimized Windows development build with
  hash-matched before/after performance evidence. A clean extraction path
  containing spaces passes binary/registry checks, Python/CLI snapshot parity,
  native snapshot and getting-started launchers, and the bundled performance
  contract comparison. Added an explicit next-milestone checklist for dense
  edits, native input/accessibility, expert review, and support/publication.
  Public-alpha release gates remain open.

- Reduced repeated dense-mesh validation work with pass-local vertex/face
  indexes, shared precise normal calculation, and source-only summary reuse.
  Validation errors, topology rules, schema, and API contracts are preserved.
  The matched v2 benchmark records 2.3–2.8× faster dense summaries with equal
  scene/snapshot/save/render contracts. A single 103k-vertex mesh still has a
  3.29 s committed edit median; the 100 ms interactive target remains open.

- Added AccessKit integration, descriptive names and keyboard focus outlines
  for core toolbar/project/timeline/Help controls, and keyboard navigation in
  command search. Accessibility acceptance with native Windows input and
  NVDA/Narrator, plus the wider panel audit, remain open. Added candidate
  support/update/rollback guidance and a repeatable dense-scene benchmark;
  measured multi-second reads, mutations, and saves remain performance work.
  Project schema and public command/action contracts are unchanged.

- Added an in-app getting-started and shortcut guide, available from the
  toolbar, Keymap menu, welcome dialog, and `--guide` startup option. Shortcut
  rows reflect the active profile and custom overrides. Fixed first-launch
  profile selection being reset between choosing a profile and starting.
  The Windows package includes `START_GETTING_STARTED.cmd`, Max/Blender/Maya
  transition guides, and an evidence-based alpha readiness checklist.
  Native OS input acceptance remains open; project schema and agent contracts
  are unchanged.

- Added bounded read-only scene summaries and world-space wireframe snapshots
  through JSON-RPC, CLI, synchronous/asynchronous Python, MCP, and the native
  editor bridge. Bounds and counts cover the complete filtered scene even
  when geometry is truncated; source IDs and evaluated IDs are distinguished.
  Native reads report editor drafts/dialogs while preserving committed data
  and history. A packaged review scene, shaded PNG, isometric SVG, and
  cross-client verification accompany the feature. Project schema and public
  command/action counts are unchanged.

- Fixed rounded bevel of the original convex outer edges after an inset and
  recess. Construction faces with bounded floating-point residuals are
  explicitly triangulated while source/final validation stays strict. A
  frozen five-command regression, cavity/UV/volume checks across 64 width and
  segment combinations, native preview/history/Save coverage, and shared
  Python/CLI/MCP/replay/render checks accompany the fix. Concave cavity-edge
  bevel and global intersection detection remain unsupported. Schema and
  public command/action counts are unchanged.

- Added shared cube-to-prop, cylinder-to-handle, and plane-to-chair modeling
  acceptance exercises with checkpoint statistics/digests, native operation
  preview/history/Save checks, and cross-client/render verification. Native
  reports distinguish synthetic egui events, catalog action handlers, and
  scripted setup; the native OS-input gate remains open.

- Added deterministic Studio, Three-Point, Product, and Overcast light
  presets. The shared `render.apply_light_preset` command, native Render
  controls, sync/async Python, CLI/JSON-RPC/MCP, journals, undo/redo, and
  packaged examples replace only the saved environment and point lights while
  preserving camera/output/sampling settings. HDR images and image-based
  lighting remain future work. Schema stays 21; the registry contains 92 scene
  commands and 51 native actions (143 entries).

- Added explicit UV0 transforms with all-mapped or selected-face targeting,
  translation, counterclockwise rotation, signed U/V scale, and pivot. Native
  staged controls include a bounded 2D source/candidate layout preview,
  atomic Save, history, and human/agent draft guards. Sync/async Python,
  generated commands, CLI/JSON-RPC/MCP, and journals share one command.
  Geometry and seams stay intact, including renderable nonplanar cages.
  Schema stays 21; the registry has 91 commands and 51 actions (142 entries).
  Full seam editing, unwrapping, atlas packing, and extra UV sets remain open.

- Added non-destructive Simple Deform with Bend, Twist, and Taper modes,
  explicit local axes/origin/reference length, inverse-transpose authored
  normals, and keyable angle/factor channels. Native draft settings, sync/async
  Python, CLI/JSON-RPC/MCP, history, journals, and sampled rendering share the
  same evaluator. Singular/inverted sections reject atomically. Schema 21
  persists the modifier and migrates schemas 1–20; the registry contains 90
  scene commands and 51 native actions (141 entries). glTF bakes sampled
  geometry and reports nonlinear morph-preservation fallback.

- Added typed property animation for supported modifier values and shared PBR
  factors, including Linear/Step scalar/RGB channels and Step-only integer/
  boolean controls. Native property/timeline editing, sync/async Python handles,
  generated commands, CLI/JSON-RPC/MCP, CPU rendering, and viewport sampling
  share the same tracks. Schema 20 persists them and migrates schemas 1–19;
  the public registry contains 89 scene commands and 51 native actions.
  Material rename/deletion and modifier lifecycle keep targets consistent.
  Applying animated modifier prefixes requires explicitly clearing their
  tracks, and glTF reports its sampled-property animation limitation.

- Added an editable XForm modifier and non-destructive Freeze transforms.
  Freeze preserves the current world-space result for viewport and render,
  retains source geometry, shape animation, and earlier modifiers, and resets
  object TRS through a final XForm. Reset transforms changes the object pose
  without compensation. Removing object transform animation requires explicit
  opt-in. Native previews and Python/CLI/MCP share the commands. Schema 19
  persists XForm and migrates schemas 1–18 in memory; the registry contains
  85 scene commands and 51 native actions (136 entries).

- Added source-face Detach/Copy and object Attach through native previews,
  typed commands, sync/async Python, CLI, MCP, and journals. Detach partitions
  compatible shape data and validates copied modifiers. Attach preserves
  world placement, UVs/normals, and resolved materials with fresh component
  remaps; explicit evaluated baking freezes animated/deformed inputs at the
  current frame. That milestone's catalog contained 82 scene commands and 49
  native actions (131 entries), with native schema 18.

- Added explicit boundary-corner and open-surface interior-edge bevels through
  shared commands, native previews, modifiers, and sync/async Python handles.
  Planar convex boundary fans can be rounded inside the sheet; two-face edges
  can be beveled while existing borders stay open. Scalar/custom profiles and
  local overlap clamping are supported. One-face boundary edges reject.
  Schema 18 persists `boundary_mode` and migrates schemas 1–17 in memory.
  The registry contains 80 scene commands and 47 native actions (127 entries).

- Added explicit edge and vertex Dissolve commands with native previews,
  sync/async Python handles, generated schemas, CLI/MCP access, history, and
  replay. Compatible planar regions preserve retained source IDs and corner
  attributes; concave/collinear contours use deterministic tessellation that
  avoids recreating requested dissolved edges. Shape-target and modifier
  failures roll back atomically. The registry contains 78 scene commands and
  47 native actions; that milestone added no persisted data to schema 17.

- Added bounded custom Bevel profile curves through the existing options
  commands, modifiers, native curve editing and sync/async Python helpers.
  Normalized samples define a monotone convex cross-section; invalid curves
  reject atomically. Schema 17 persists the optional curve and migrates
  schemas 1–16 without rewriting files on open. Existing scalar profiles keep
  their solver path and the registry stays at 76 commands and 46 actions.

- Added explicit Bevel miter modes (Auto/Patch/Sharp) and optional uniform
  width clamping to selected/all-edge commands and modifiers. New options
  results report requested/effective width and clamping; legacy defaults keep
  their geometry and IDs. Native previews and modifier controls share the
  same solver as Python/CLI/MCP. Schema 16 persists the settings and migrates
  schemas 1–15 in memory. The registry contains 76 commands and 46 actions.
  Concave/saddle miters and open-boundary bevel remain open; bounded custom
  profile curves are covered by the release entry above.

- Added absolute loop-cut offsets in object-local meters and existing-edge
  slide for complete quad loops or boundary-ended chains, including neighboring
  selected loops. Native numeric previews share Apply/Cancel/Save/undo with
  Python, async handles, CLI and MCP. Slide preserves source IDs, UVs, materials,
  selection sets and shape animation, with atomic rail/geometry validation.
  The public registry contains 73 scene commands and 46 native actions (119 entries).

- Added explicit extrude/inset options through native previews and shared
  generated commands: individual-face and local-direction extrusion, and
  distance/percentage inset for individual faces or coplanar convex regions.
  Existing commands retain their defaults and topology IDs. The public registry
  now contains 71 scene commands and 45 native actions (116 entries).
- Added session-local viewport increment snapping for Move (0.1 m), Rotate
  (5°), and Scale (10%), with configurable steps, fixed drag-origin rounding,
  World/Local component support, cancellation, exact numeric entry, and Auto-key.
- glTF export preserves compatible POSITION/NORMAL morph targets, names/current
  weights, and LINEAR/STEP shape-weight animation alongside transform channels.
  Overlapping targets and unsupported modifier stacks bake with explicit
  warnings; mixed weight interpolation retains current weights and targets.
  Morph import and full glTF round-trip remain open.

- Added plane, cylinder, and UV sphere primitives with bounded source topology,
  UV0, native + Create/F3 dimensions, generated commands, sync/async Python
  handles, dry-run, undo, save/reopen, replay, and a shaded portable sample.
- Added interactive loop-cut hover placement: click a visible seed, slide the
  candidate, and confirm with a second click or Enter. Numeric controls remain
  available; transient hover, chosen drafts, save failures, cancellation,
  stale-state guards, history, and all four profiles have native coverage.
- Native schema 15 embeds supported glTF PNG/JPEG base-color images from data
  URIs, buffer views, and safe local relative files. Content-addressed payloads
  remain available before first save, after source deletion/Save As, through
  undo/replay, and inside project packs. Schemas 1–14 migrate in memory;
  command journals retain their existing exact-schema replay requirement.
- MCP ezee_render can return an opt-in inline PNG with the same structured
  metadata and artifact. Preview bytes are bounded; omission preserves render
  success. Tool descriptions now have an explicit tested context budget.
  The public registry contains 69 scene commands and 45 native editor actions.

- Added multiple loop cuts: 1–64 evenly spaced rings, normalized group slide,
  native preview/Apply/Cancel, Python and async handles, CLI/MCP access, source
  edge chains, face lineage, dry-run, undo/redo, persistence, and journal replay.
  Single-cut behavior and IDs remain compatible. Added a portable loop demo.
- Added freehand lasso component selection (`Shift+B`) in all four profiles,
  with visible-only/select-through, replace/add/subtract, full boundary
  containment for concave lassos, cancellation, one-step undo, and no-op
  handling. Self-intersecting or degenerate polygons leave selection unchanged.
- glTF export now embeds PNG/JPEG base-color images as self-contained PNGs,
  preserving PBR factors, UV0, sampler behavior, color space, and image
  orientation. Missing images produce explicit factor-only warnings. Embedded
  image import remains unsupported and now reports that limitation clearly.
  The public registry contains 66 scene commands and 44 native editor actions.

- Added Fill holes and Triangulate faces through shared Rust commands, native
  previews, Python/object handles, CLI, and MCP. Fill supports planar convex,
  concave, and collinear boundary loops, preserves winding/attributes, and
  rejects incomplete, self-intersecting, nested, or coplanar-overlapping input.
  Triangulation preserves UV seams, corner normals, material slots, and face
  lineage. Both include atomic rollback, Save, history, and replay coverage;
  the public registry now contains 65 commands and 43 native actions.

- Added component box selection with visible-only/select-through modes,
  Shift-add, Ctrl-subtract, cancellation, and one-step undo. Shared source-ID
  selection commands provide All/None/Invert/Grow/Shrink/Linked and edge
  Boundary/Loop/Ring through native controls, generated Python, SDK handles,
  CLI, and MCP. The public registry contains 63 commands and 41 native actions.

- Added Bridge edge loops as a shared, previewable modeling command. It joins
  two complete boundary loops with unequal-count support, spans, twist, taper,
  UV/material propagation, atomic rollback, undo/redo, save/reopen, journal
  replay, native operation controls, Python helpers, and generated CLI/MCP
  schemas. The native panel also exposes deterministic weld by distance.

- Added native isolated shape-target authoring with named targets, source
  vertex/edge/face Move/Rotate/Scale, full-strength cage display, keyed weights,
  atomic Save, undo/redo, and live-agent draft guards. The matching
  `animation.transform_shape_key` command and Python client/object-handle
  helpers edit a single target while preserving the basis and other shapes.

- Added a compact native keyframe editor below the timeline. Filter tracks by
  active/all object and Transform/Shape weights, select exact subframe keys,
  retime without overwriting occupied frames, edit transform values or shape
  weights, switch Linear/Step interpolation, delete keys, and use one-step
  Apply/Undo/Redo. Pending key drafts participate in atomic Save and block live
  agent writes with `ui_busy` until applied or reset. Added focused regression
  tests plus a `--smoke-keyframes` native verification path.

- Added the first weld/merge-by-distance modeling command. `mesh.merge_vertices`
  clusters explicit source vertex selections deterministically, retains the
  lowest stable representative, remaps UVs and face materials, triangulates
  non-planar surviving polygons, reports topology lineage, and rejects invalid
  results atomically. It is available through the generated CLI/Python/MCP
  command surface with undo, dry-run, revision guards, and save/reopen tests.

- Added integer-compatible Python scene handles. `ObjectHandle` and
  `ModifierHandle` retain only stable IDs and the owning client, fetch scene
  data on demand, expose fluent modeling/read helpers, and remain compatible
  with existing integer-ID scripts. `AsyncClient` returns awaitable
  `AsyncObjectHandle` values; stale project and cross-client misuse are
  rejected before a request is sent. MCP now publishes Rust-backed output
  schemas for typed execution, history, document save/open, command-log reads,
  and asynchronous render jobs.

- Added Rust-backed MCP output schemas for major read and artifact tools:
  inspection, selection sets, objects, edges, materials, evaluation, assets,
  render metadata/frame ranges, glTF/OBJ reports, and command-log writes.
  Representative live structured payloads are validated against the advertised
  schemas in the MCP subprocess suite.

- Added executable native editor actions through the authenticated bridge.
  `Client.native_action()`, `AsyncClient.native_action()`, and MCP
  `ezee_action` run the shared action catalog with project/revision guards;
  pending native drafts and document dialogs return `ui_busy`, while headless
  clients return `bridge_required`. Results include status, digest, and
  revision-change metadata.

- Native editor Python action methods are now generated from the public Rust
  registry. Use `app.actions.ui_frame_all()` (or the async equivalent) for
  typed discovery with the same stable action names and result shape.

- The generated native-action name union now feeds the MCP `ezee_action` input
  schema, keeping accepted action names synchronized with the Rust registry.

- The complete MCP `ezee_action` input/output tool contract is now generated
  from the public registry and checked into `python/ezee/action_contract.py`;
  registry drift fails the generated-output test.

- Added a combined public registry for the 62 scene commands and 28 native
  editor actions. `ezee registry`, JSON-RPC `registry.discover`, Python
  `Client.registry()`, and MCP `ezee_registry` now expose one versioned catalog
  with stable `kind`, context, permissions, execution method, documentation,
  and command schemas. See `docs/REGISTRY_REFERENCE.md`.

- Added the asynchronous Python SDK facade with awaitable generated commands,
  explicit `AsyncRenderJob` handles, progress-event iteration, cancellation,
  and explicit reconnect/session replacement. It reuses the existing protocol
  and never retries a potentially committed mutation implicitly.

- Added persistent named component selections in native schema 14. Save/apply/
  delete commands, Python/MCP reads, native Properties controls, migration,
  undo/redo, save/reopen, stale-ID validation, and topology invalidation all
  share one deterministic contract.

- Added portable `.ezee-pack` handoffs through `python -m ezee.project pack`
  and `unpack`. Packs include referenced textures, project/schema identity,
  sizes, SHA-256 checksums, and explicit missing-asset records. Extraction
  validates the project against the manifest, rejects traversal and tampering,
  refuses accidental overwrites, and stages files before writing them.

- Added the canonical `examples/agent_workflow.py` fixture and
  `docs/AGENT_WORKFLOW.md`. It crosses modeling, PBR, modifiers, animation,
  deterministic rendering, command-log replay, missing-asset diagnostics, and
  structured stale-revision/validation/cancellation recovery. Autosave now
  suppresses recovery copies whose saved source already has the same digest
  and cleans incidental recovery `.bak` files.

- Added the read-only `protocol.compatibility` contract across JSON-RPC,
  Python (`Client.compatibility()`), MCP (`ezee_compatibility`), and the CLI
  (`ezee compatibility --json`). It reports schema/registry/log versions and
  makes the strict cross-version journal replay policy explicit.

- Added the EZEE fallback keymap, a first-launch preset chooser, and
  schema-backed keymap metadata. Max, Blender, Maya, and EZEE profiles persist
  independently from shortcut overrides.

- Added bounded local autosave and crash recovery discovery. Recovery files are
  digest-verified, kept outside project folders, never capture pending drafts,
  and are offered in a startup dialog without overwriting the source project.

- Added schema-13 ordered material slots and transactional per-face material
  assignments. Slots propagate through topology edits and modifier evaluation,
  resolve in CPU/GPU shading, are exposed through the native material inspector,
  Python/MCP command APIs, and export as separate glTF material primitives.

- Added opt-in push render progress for long-lived JSON-RPC transports and the
  authenticated native bridge. `render.job.subscribe` enables coalesced
  `render.job.progress` notifications and `render.job.unsubscribe` disables
  them. The Python SDK adds `render_subscribe()`, `render_unsubscribe()`, and
  non-blocking `poll_events()` while status polling remains compatible.

- Added asynchronous render jobs for agents. `render.job.start` returns a UUID
  immediately; `render.job.status` reports row/frame progress and final render
  metadata, while `render.job.cancel` requests cancellation. The Python SDK and
  MCP adapter expose the same contract. Command executions now include a stable
  transaction ID, deduplicated changed object IDs, and a warnings array.

- Render artifacts now include reproducibility metadata: application and project
  schema versions, platform, renderer identity, frame, seed, image digest,
  evaluated triangle count, and asset diagnostics. Still and frame-range output
  use the same metadata contract across the CLI, JSON-RPC, Python, and MCP
  surfaces.

- Added cached triangle-BVH hard point-light shadows to the GPU material preview.
  Displayed evaluated meshes, animation and pending geometry feed per-pixel
  visibility rays. Devices without fragment storage buffers keep the direct
  lighting preview and show a fallback label.

- Added a production viewport geometry cache. Evaluated local triangles, edge
  topology, world-space shadow triangles, and per-object GPU vertex buffers now
  survive camera-only redraws and invalidate on displayed geometry, animation,
  transforms, materials, selection, source-cage, visibility, and disposable
  preview changes. Added an opt-in dense-terrain benchmark with recorded
  machine-specific cold/warm timings.

- Added parameter-driven viewport previews for Extrude, Inset, Loop cut,
  selected-edge/vertex Bevel, and Bevel all-edges. Cached candidates reuse exact
  validated commands, preserve live IDs/revision/history, support cancellation,
  and commit through Apply or atomic Save. Source picking/gizmos pause while
  camera navigation remains available; live-agent writes are guarded and reads
  use committed geometry. Native smoke verifies 18 tool/profile cases.

- Extended the GPU material preview to evaluate every saved point light (up to
  the schema's 32-light limit), with bounded uniform uploads and regression
  coverage. Matched the CPU GGX/Smith direct-light formula and two-sided normals.
  The Render panel generates unused light names and disables Add at the limit.
  The subsequent BVH shadow change above adds hard point-light visibility;
  environment lighting and reflected paths still differ from the CPU renderer.

- Added read-only mesh diagnostics for source cages, frame-aware viewport/render
  meshes, and raw mesh JSON. Findings include stable codes, affected IDs, repair
  suggestions, and separate planar-tool/renderable validity. CLI, Python,
  JSON-RPC, MCP, and a native diagnostics window share the report. Added seven
  original topology fixtures; the native window can select source findings.

- Added atomic component Move/Rotate/Scale for selected vertices, edges, and
  faces through the native editor, CLI, Python SDK, JSON-RPC, and MCP. Validated
  previews support Local/World space, selection-center or custom pivots,
  undo/redo, shape-key alignment, and deterministic save/replay.

- Added OBJ/MTL convenience import through the shared undoable scene command,
  CLI, JSON-RPC, Python, and MCP. It preserves supported polygons, UV seams,
  corner normals, grouping, and scalar MTL values with explicit warnings.
- Added a native Import panel for OBJ and glTF, draft/dialog guards, framing,
  visible warnings/errors, and a deterministic `--smoke-import` capture path.

- Added glTF 2.0 JSON import through CLI, Python, JSON-RPC, and MCP, with
  mesh/accessor validation, scalar PBR materials, flattened hierarchy
  transforms, camera, point lights, basic transform animation, and Y-up/Z-up
  conversion. Imports use one undoable transaction and embed resolved data in
  command journals. See `docs/INTERCHANGE.md` for the supported subset.

- Added a native Render preview window that presents the exact CPU render
  artifact after Render PNG, with dimensions and pixel digest plus a reopen
  button in the Render panel.
- Routed the GPU viewport's first point-light and environment inputs from the
  persisted render settings and added a native parity smoke capture.
- Added a versioned command journal with embedded base snapshot, typed commands,
  undo/redo, origin/action, revision, content, and allocation-state metadata.
- Added atomic journal export and verified replay through the CLI, JSON-RPC,
  Python SDK, and MCP. Replay rejects version, base, sequence, digest, and
  allocation mismatches without partial mutation.
- Added self-contained glTF 2.0 export through the CLI, JSON-RPC, Python SDK,
  and MCP. The exporter includes evaluated render geometry, scalar PBR factors,
  transforms, camera, point lights, UV0 when complete, and transform animation;
  reports baked modifiers, sampled shape keys, and texture-factor limitations.
- Added the first non-destructive Mirror modifier slice with X/Y/Z object-local
  axes, positive-half bisect, merge-on-plane distance, clipping validation,
  viewport/render visibility, native inspector controls, and Python/MCP command
  coverage.
- Added the initial non-destructive Array modifier with bounded count, constant
  local offset, repeated object-space translation/rotation/scale steps, fresh
  component IDs, viewport/render visibility, native inspector controls, and
  CLI/JSON-RPC/Python/MCP coverage. Native projects save schema 12; schema 10
  projects migrate in memory while preserving their typed Array and Solidify
  values, schema 11 adds typed Subdivision values, and schema 12 adds typed
  Weighted Normal values with optional corner normals.
- Added the initial non-destructive Solidify modifier with thickness/offset,
  triangulated inner/outer shells, boundary side closure, visibility controls,
  native inspector controls, and CLI/JSON-RPC/Python/MCP coverage.
- Added the initial non-destructive Catmull-Clark Subdivision modifier with
  bounded levels 0–4, separate viewport/render settings, smooth boundary
  handling, UV propagation, triangle-stack refinement, native inspector
  controls, schema 11 migration, and CLI/JSON-RPC/Python/MCP coverage.
- Added a session-only evaluated-geometry cache keyed by target, frame, and
  modifier prefix. Later modifier edits reuse unchanged earlier prefixes and
  replace only the affected branch; cache state is excluded from project
  serialization and content digests.
- Added the initial non-destructive Weighted Normal modifier with strength,
  independent viewport/render visibility, area-weighted per-face-corner normals,
  native inspector controls, CPU/GPU/glTF shading support, schema 12 migration,
  and CLI/JSON-RPC/Python/MCP coverage.

## 0.1.0 development — 2026-10-26

- Rust workspace with a shared modeling core, CLI, native egui/wgpu UI, and a Python SDK.
- Cube primitives, object transforms/visibility/duplication/deletion, face selection.
- Region extrusion and convex face inset with topology validation and ID remapping.
- Canonical edge discovery/selection and quad loop cut through open strips or closed rings,
  with continuous offsets, split-edge mappings, face lineage, and native/Python/MCP controls.
- Native schema 2 persists edge selections and migrates schema 1 on open.
- Atomic batches, dry runs, revision guards, multi-step undo/redo, stable content digest.
- Versioned native project save/open with backups and unknown-schema rejection.
- Depth-tested perspective viewport with grid, orbit/pan/zoom, picking, transform handles,
  and a direct-light metallic/roughness material preview.
- Initial Max/Blender/Maya keyboard and navigation profiles; full compatibility is ongoing.
- JSON-RPC stdio service, generated command JSON Schema, Python process integration tests.

- Local MCP stdio adapter with generated command input schemas and revision guards.
- First Bevel kernel: closed-manifold all-edge chamfer with numeric width, one
  segment and midpoint profile, as a destructive command or an evaluated modifier.
- Typed modifier stack with object-local stable IDs, mute, viewport/render
  visibility, reorder, remove, prefix apply, dependency keys, and transactional
  evaluation errors. Schema 3 persists stacks and migrates schemas 1 and 2.
- Native modifier panel with scrolling and source-cage component editing;
  Python/MCP evaluation, edit, apply, save/reopen, and rollback integration tests.
- Schema 4 shared PBR materials with scene-linear color conversion, emission/AO,
  transactional edit/rename/remove/unassign commands, `scene.material`,
  `ezee_material`, and the native inspector.
- Native save protection includes transform/modifier/material drafts atomically,
  guards Open/Close replacement with Save/Discard/Cancel, preserves failed saves,
  and persists the selected Max/Blender/Maya profile in validated local settings.
- Schema 5 adds project-relative PNG/JPEG base-color texture references, bounded
  decode and linear sampling, missing-asset/UV diagnostics, UV0 box projection,
  topology propagation through modeling and Bevel evaluation, native GPU texture
  caching, `project.assets`, and the `ezee_assets` MCP read tool.
- Schema 5 also persists render settings and adds a deterministic CPU triangle
  tracer with PNG output through `ezee render`, `project.render`, Python, and
  MCP `ezee_render`. It supports scalar PBR, base-color textures, point lights,
  environment, hard shadows, limited reflection, cancellation hooks, and digests.
- Schema 6 adds persisted current-frame state, transform keyframes, object-local
  shape keys with animated weights, frame-aware viewport/evaluation, single-frame
  rendering, and a native timeline key button. Schema 7 adds playback range/FPS,
  linear or stepped interpolation per key, native range controls, and streamed
  numbered frame-range rendering through CLI/Python/JSON-RPC/MCP. Schemas 1–6
  migrate in memory to schema 7.
- Schema 8 adds persisted vertex selection, vertex/edge/face component deletion,
  incident-face cleanup, unused-vertex cleanup, native vertex picking, and
  Max/Blender/Maya vertex-mode bindings. Schema 7 projects migrate in memory to
  schema 8.
- Selected-edge bevel through native Edge mode, CLI/JSON-RPC, Python, and MCP.
  Supports disjoint convex edges on closed meshes with UV inheritance, final
  face lineage, retired IDs, dry runs, undo/redo, save/reopen, and atomic failure.
  Connected planar miters and bounded scalar profiles are covered; bounded
  custom curves are described above. Explicit modifier masks are described below.
- Connected selected-edge runs, complete three-edge corner miters, and convex
  selected-vertex bevel through native Vertex mode, CLI/JSON-RPC, Python, and
  MCP. Adjacent vertex selections, UV propagation, cap triangulation, source
  face lineage, dry runs, undo/redo, save/reopen, and atomic shape-key or
  modifier failures are covered. Bounded multi-segment edge bevel, scalar
  profiles, and the custom profile curves described above are supported.
- Bevel modifier masks: explicit canonical edge or vertex IDs, bounded vertex-mask
  rules, native draft controls, Python/MCP schema exposure, schema 9 persistence,
  target visibility, reorder/apply, dry-run, rollback, save/reopen, and native
  mask smoke coverage. Schema 8 modifiers migrate with empty masks and retain
  all-edge behavior.
- Opt-in live native-editor bridge: loopback TCP with an atomic,
  token-authenticated descriptor; shared scene, revisions, selection, undo/redo,
  save/open, Python, and MCP access; draft and dirty-document guards; bounded
  clients and packets; snapshot rendering; connected-client status; clean
  descriptor cleanup; and a real GPU integration test. Start with
  `ezee-app --agent-bridge <descriptor.json>` and connect with
  `Client(bridge=...)` or `python -m ezee.mcp --bridge ...`.
- Viewport interaction hardening: gizmo shafts and tips are pickable while the
  center remains a selection area, Shift-clicking empty space preserves a
  component selection, pointer release outside the viewport still commits one
  transform command, stale/focus-lost/Escape gestures cancel safely, and frame
  selected follows the current animated/evaluated geometry. Rendering, picking,
  vertex markers, and framing share pending transform previews. Synthetic egui
  interaction tests cover all three input presets and shared undo/redo.
- Explicit Frame All and perspective/orthographic switching, with left-panel
  controls, command-palette entries, current-projection overlay, and shared
  `Home` / `5` bindings in Max, Blender, and Maya presets. Camera tests cover
  hidden objects, pending previews, parallel projection, scale preservation,
  round trips, and component picking.
- Named viewport controls for Top, Bottom, Front, Back, Left, Right, Camera,
  and User, including top/bottom-safe camera up vectors, render-camera framing,
  user-view restore, command-palette entries, and regression coverage.
- Native current-frame pose editing with an explicit session-local Auto-key
  policy. Gizmo and numeric transforms edit the base pose when off, or create /
  replace one current-frame key when on, preserving existing interpolation and
  using the same preview, undo, save, and revision guards.
- Animation sampling now returns an exact-frame transform or shape-key key
  before applying the preceding key's Step interpolation, so replacing a pose
  at the current frame evaluates immediately and deterministically.
- Native F3 action palette now searches every shipped editor action by name or
  description, shows the active Max/Blender/Maya shortcut (including mesh
  context), and dispatches the selected action through the shared UI path.
- The viewport now has a right-click context menu backed by that same native
  action catalog, shortcut display, descriptions, and dispatcher.
- The bottom status bar now shows operation feedback with the active mode, tool,
  frame, units, orientation, snapping, and Auto-key state.
- The selected Max, Blender, Maya, or EZEE keymap is visible in the status bar after
  switching profiles.
- Added an editable per-profile shortcut override editor with case-insensitive
  key names, explicit unbinding, duplicate-conflict explanations, one-click
  conflict unbinding, reset-to-preset, atomic persistence, and override
  backups separate from shipped keymap presets.
- Added a non-modal modeling Operation panel for Extrude, Inset, Loop cut, Bevel
  selection, and Bevel all-edges parameters. Apply commits one existing command
  transaction; selection guidance, Reset values, and failure feedback stay in
  the panel. Native smoke and transaction tests cover revision-neutral opening,
  one-step Apply, and Undo/Redo restoration.
- Added a versioned generated scene-command registry. All 48 typed Rust commands
  expose metadata and compact or schema-rich discovery through CLI, JSON-RPC,
  Python, and MCP. The registry generates typed `app.commands.*` methods and
  `docs/COMMAND_REFERENCE.md`; CI checks freshness and real request/result
  schemas for every shipped command.

Advanced bevel modes, additional modifiers, richer animation playback, glTF,
remote transport, long-job progress/cancellation, and the
unified registry for native-only UI actions remain unimplemented. This is a
development slice, not the public alpha.
Verified V14 package: `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v14-verified-20261031.zip`; extraction authority: `artifacts/verify alpha responsive-v14-verified 20261031/verification.json`. Public-alpha gates remain open.



