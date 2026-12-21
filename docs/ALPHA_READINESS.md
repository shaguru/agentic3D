# Alpha readiness checklist

This page is the human-facing release gate for the current EZEE development
build. It distinguishes verified behavior from work that still needs evidence.
It is intentionally separate from the larger product roadmap, which contains
future features and non-goals.

## Native modeling and inspection - 2026-12-08

The [same-build four-tool fixture](acceptance/PROFILE_MODELING_MATRIX_20261208.md) passed on all three compatibility presets, and the [scene inspection benchmark](../benchmarks/README.md#full-scene-inspection) met 200 ms on the documented ordinary-scene corpus. These are specific release-candidate results. The [Windows document-safety fixture](acceptance/NATIVE_DOCUMENT_GUARDS_20261208.md) subsequently passed on that executable. Screen-reader and expert sessions, viewport performance, and public release gates below still require evidence.

## V13 source integration — 2026-10-31

V13 freezes pass-local mesh validation indexes and loopback client-lifecycle
cleanup while preserving schema/API compatibility and the V12 evidence below.
Temporary position/directed-edge maps, component/corner sets, max-ID checks,
compact fan counts, and a shared visited array add no persistent cache. Two new
cases in the eight-test `validation_index` suite preserve near-`u64::MAX`
allocator behavior and sparse/reversed fan/directed-edge diagnostics. The bridge
RAII guard removes event subscriptions and joins writer threads on malformed
UTF-8, disconnect, or write failure. Two real loopback regressions cover the
multi-client draft/dialog, dry-run, stale-revision, rediscovery, commit,
undo/redo, and replay workflow.

Final validation passes **586 Rust tests / 0 failed / 13 ignored**, including
**195 native-app tests / 10 ignored**; exact-release Python records **228 cases:
227 passed / 1 opt-in native skipped**. Strict Clippy and formatting pass. The
release CLI/app hashes are
`71dcf5103e595ced3a2e58ed8e6b3d4ec97093de0f20e4622754c6477240da20` /
`96b2d0913938cb5594826b18c4b12c484c301b0ff8bd643808543e7c276872f6`.

The dense validation-index comparison records **343.1921 ms → 338.5902 ms**
(a **1.3409% descriptive reduction**) and undo **534.8 ms → 531.2498 ms** with
all preservation checks passing. The isolated validation stage varies
**214.9738 ms → 218.6811 ms**, so no isolated speedup is claimed; the 100 ms
gate remains open. V12-to-V13
headless contracts are equal; descriptive source/viewport/snapshot reductions
are roughly 43–49%. Exact-app scripted empty/default startup is **705.7920 ms /
851.0122 ms**; default cold **1023.9111 ms**, warm **36.0632 ms**, orbit
**34.0861 ms**, preview **246.7829 ms**, Apply **807.3992 ms**, Save **1102.8627
ms**, and render **28.4010 ms**. All five native preservation checks pass.
These measurements do not establish native input, presentation FPS, interactive
startup, or responsiveness acceptance.

The intended package is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Native input, NVDA/Narrator and expert review,
presentation FPS, interactive/cache-qualified startup, committed-edit and save
responsiveness, support, publication, Boolean, and sustained-fuzzing gates
remain open. V12 package and source evidence remains immutable below.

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

[Progress](PROGRESS.md#v12-source-integration--2026-10-31) records candidate-owned
component transforms, atomic public-object rollback, conditional shape-target
indexing, dialog focus/shortcut fixes, stricter performance evidence, and seeded
topology/rollback coverage. The earlier parallel-next baseline was **572 Rust /
227 default-debug Python passed**; its Python binary was not release-bound.
Final V12 validation passes **581 Rust tests / 13 ignored**, including **192
native-app / 10 ignored**, and exact-release Python **228 cases: 227 passed /
1 opt-in native skipped**. Formatting, strict Clippy, generated references, and
release compilation pass.

Release SHA-256 values are CLI
`fa457f7963246e25bec808b8bd1c915721e6380a7afefded0107382e38eb98d0` and app
`98ccc514047dfd56c87f0502ac71439c6ffd3385afe63f8b098baea54608076b`.
The ordinary-release component comparison records **401.5758 ms → 343.2042 ms**
on one 103,041-vertex mesh, preserving all recorded contracts; the **100 ms gate
remains open**. Current-harness headless evidence retains equal normalized
contracts. Exact-app scripted empty/default startup is **795.7039 ms /
803.7071 ms**; all five native preservation checks pass. The input, reader,
presentation FPS, interactive/cache-qualified startup, and responsiveness
acceptance flags remain false. Direct **8 primitive / 38 operation** panel
cases strengthen focus semantics; generic current-pass opener validation and
real reader traversal remain open.

The V12 development package is named
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v12-20261031.zip`; its external
fresh-extraction authority is
`artifacts/verify alpha responsive-v12 20261031/verification.json`.
Extraction success is not preclaimed. V11b and older packages remain immutable
historical snapshots. Native-input, reader/expert, presentation, qualified
responsiveness, support, and publication gates remain open.

## V11b source integration — 2026-10-31

[Progress](PROGRESS.md#v11b-source-integration--2026-10-31) records the final
palette-focus fix, exact app hash, native-v2 reports, and validation scope:
unchanged core/CLI V11 tests plus the final **177 passed / 10 ignored** app run
give **562 passed / 13 ignored** in aggregate. Python remains **215 passed /
1 opt-in native skipped** out of 216 cases; final checks pass. The final package
is `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v11b-20261031.zip`; external
acceptance is authoritative at
`artifacts/verify alpha responsive-v11b 20261031/verification.json` and is not
preclaimed here. V11 below is historical. All native-input, reader/expert,
presentation, qualified responsiveness, support, and publication gates remain open.

## V11 source integration — 2026-10-31

[Progress](PROGRESS.md#v11-source-integration--2026-10-31) records the completed
V11 source integration: primitive cancellation/focus restoration, operation-error
live semantics, true empty-scene startup measurement, and generated topology
invariant/rollback coverage. Final-source validation passes **561 Rust tests /
13 ignored** (including **176 native-app / 10 ignored**) and **216 Python cases:
215 passed / 1 opt-in native skipped**; formatting, strict Clippy, generated
references, and release compilation pass. Exact hashes and native-v2 reports
are indexed in Progress. The empty/default startup records are **634.8398 ms /
659.6163 ms** (one sample each); all five preservation checks pass.

The V11 package is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v11-20261031.zip`; its external
fresh-extraction record is
`artifacts/verify alpha responsive-v11 20261031/verification.json`, whose
result is authoritative and not preclaimed here. The new measurement mode
does not establish warm-cache interactive startup; native-input, reader/expert,
responsiveness, support, and publication gates remain open. V10 below retains
historical build evidence, including the unchanged exact-hash headless CLI run.

## V10 source integration — 2026-10-31

The historical V10 Windows x64 development package is named
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v10-20261031.zip`.
[Progress](PROGRESS.md#v10-source-integration--2026-10-31) records source
validation and the external fresh-package requirements. Use the adjacent
`.zip.sha256` and internal `BUILD_INFO.json` for archive and binary identity;
`artifacts/verify alpha responsive-v10 20261031/verification.json` is the
authoritative extraction result.

Final-source validation passes **551 Rust tests / 13 ignored**, including
**171 native-app tests / 10 ignored**. The final-release CLI passes **213
Python cases: 212 passed / 1 opt-in native skipped**. Formatting, strict
Clippy, generated references, and release compilation pass; Progress records
the exact binary hashes and validation logs.

The cache-ownership change measures **376.7154 ms** versus the preserved v9b
rerun's **560.3352 ms** on the ordinary release dense component fixture. The
comparison preserves topology, selection, undo, and save/reopen parity;
the **100 ms gate remains open**. Status live-region and ordered-input
regressions strengthen synthetic accessibility/evidence coverage. The v9b
capture retry failed before input (`artifacts/native-cua-attempt-v9b-20261031.json`),
so no OS-input or native screen-reader gate is closed by this integration.

The exact final-app probe is `artifacts/native-performance-v10-20261031.json`:
default-cube startup **550.5201 ms**, dense cold **973.3393 ms** (one sample
each), and medians warm **33.5548 ms**, orbit **33.2003 ms**, numeric preview
**200.2189 ms**, Apply **810.2791 ms**, Save **1,132.5348 ms**, and render
**45.7021 ms**. All preservation checks pass. Headless evidence at
`artifacts/alpha-performance-after-v10-20261031.json` has equal normalized
contracts in the adjacent comparison record. These scripted measurements do
not establish native input latency, presentation FPS, reader acceptance,
empty-scene startup, or a passing responsiveness budget.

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

Run `START_EZEE.cmd` for the application, `START_GETTING_STARTED.cmd` for the
guide, or `START_AGENT_SNAPSHOT_DEMO.cmd` for the agent-review sample. The public
contract remains schema 21, readable schemas 1–21, and registry 92/51/143.
`public_alpha_gates_complete` remains false: OS input, screen-reader/expert
review, responsiveness, support-policy decisions, and publication gates are open.

## Historical verified v9 package — 2026-10-31

- **Historical verified build:** `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v9-20261031.zip`
- **Checksum authority:** the adjacent `.zip.sha256` identifies the archive; internal `BUILD_INFO.json` identifies the binaries independently
- **Packaged CLI SHA-256:** `8d39674e778a757129903dd54ac71abc992db68f5966b8b7e6807d1aa9ef4230`
- **Packaged app SHA-256:** `7d803b68db6f6556a7b4b946cc0cac275aedb974e32313922b519ab17dbaecf4`
- **Historical package (v6):** `ezee-3d-0.1.0-dev-alpha-responsive-v6-20261029` (archive SHA-256 `c974655e39860b33fb73ceb3d0016f454cc7db00486d867b51154d93ebc97248`)
- **Prior verified package (v6d):** `ezee-3d-0.1.0-dev-alpha-responsive-v6d-20261029` (archive SHA-256 `f30b74bf98865c4cb84ae2367350c162a92ea92e6cc264973520c9140a8ff530`)
- **Other historical v6 packages:** `ezee-3d-0.1.0-dev-alpha-responsive-v6b-20261029` and `ezee-3d-0.1.0-dev-alpha-responsive-v6c-20261029`
- **Earlier responsive packages:** v5b/v5; v4 remains the earlier baseline
- **Native-input helper:** v9 includes the latest `tools/verify_native_os_input.py`; delivery attempts remain separate from observed workflow acceptance
- **Schema:** 21
- **Public registry:** 92 scene commands, 51 native actions, 143 entries
- **Rust verification:** the full workspace suite passed, including native-app 169 passed / 10 ignored; formatting, strict workspace Clippy, and release build passed
- **Historical Python verification:** 204 cases; 203 passed and one opt-in native case skipped
- **GPU smoke:** RTX 3090 Ti/Vulkan native bridge and snapshot checks passed
- **Public alpha gates:** `public_alpha_gates_complete: false` in the v9 verification; OS-input, screen-reader, expert-review, performance, support, and publication gates remain open

Extract the ZIP into a new directory and run `START_EZEE.cmd` for the normal
application, `START_GETTING_STARTED.cmd` for the guide, or
`START_AGENT_SNAPSHOT_DEMO.cmd` for the compact agent-review sample. The fresh
package verification record is
`artifacts/verify alpha responsive-v9 20261031/verification.json`. The package
also includes support/accessibility documentation, a runnable headless
benchmark, before/after comparison, and its CLI-hash-matched raw record in
`evidence/alpha-performance.json`.

The recorded v9 archive is an immutable historical development snapshot.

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
`artifacts/roadmap-v8-clippy.log`. Raw records are
`artifacts/native-performance-v8-20261030.json`,
`artifacts/alpha-performance-after-v8-20261030.json`, and
`artifacts/alpha-performance-comparison-v8-20261030.json`. Historical v8c
extraction is `artifacts/verify alpha responsive-v8c 20261030/verification.json`.
These records belong to the v8 binaries, not the current candidate.

## Historical v9 source evidence — 2026-10-31

V9 adds a single-command component-transform validation fast path, exact-byte
buffered atomic saves, and guarded Windows pointer-click dispatch. The current
digest-contract suite passes nine cases; command-log and component-transform
suites pass seven and five cases. The OS-input helper passes seven cases,
covering conservative preflight/foreground and click-dispatch guards.

Raw records are `artifacts/native-performance-v9-20261030.json` (native run on
2026-10-31; filename retained),
`artifacts/alpha-performance-after-v9-20261030.json`, and
`artifacts/alpha-performance-comparison-v9-20261030.json`. The headless
comparison retains equal normalized contracts. The single-mesh stage diagnostic
is `artifacts/apply-perf-investigation-after.json`, compared with
`artifacts/apply-perf-investigation-before.json`. All public-alpha gates remain
open.

## Implemented human workflow

These capabilities have core, synthetic egui, and/or native GPU evidence.
They do not establish complete OS-input or expert-usability acceptance.

- [x] Choose a 3ds Max, Blender, Maya, or EZEE keymap at first launch.
- [x] Create cube, plane, cylinder, or UV sphere primitives.
- [x] Navigate, frame, switch projection, choose named views, and select source components.
- [x] Box/lasso selection, Select through, component selection modification, and named selection sets.
- [x] Numeric and gizmo Move/Rotate/Scale with Local/World component orientation and session snapping.
- [x] Edit with Extrude, Inset, Loop Cut, Bevel, Bridge, Weld, Fill, Triangulate, Dissolve, Detach, and Attach; supported operation panels offer disposable previews and Apply/Cancel, and commands are undoable.
- [x] Edit ordered Bevel, Mirror, Array, Solidify, Subdivision, Weighted Normal, XForm, and Simple Deform modifier stacks.
- [x] Assign PBR materials, UV0, project-relative textures, material slots, and supported property animation.
- [x] Key transforms and shape-key deformation, scrub the timeline, and render deterministic PNG stills or frame ranges.
- [x] Save, reopen, autosave, recover, inspect diagnostics, and use the native operation panels.

The detailed human guides are [Human quick start](HUMAN_QUICKSTART.md),
[3ds Max to EZEE](MAX_TO_EZEE.md), [Blender to EZEE](BLENDER_TO_EZEE.md), and
[Maya to EZEE](MAYA_TO_EZEE.md).

## Verified agent workflow

- [x] The CLI, Python SDK, JSON-RPC, and MCP adapters share the Rust command path.
- [x] Commands have typed schemas, stable names, structured validation, revision guards, dry-run support, undo/redo, and deterministic digests.
- [x] Headless create/edit/save/reopen/render/journal workflows are covered by release tests.
- [x] `scene.summary` and `scene.snapshot` provide bounded, deterministic scene metadata and wireframes for review.
- [x] The authenticated loopback bridge supports explicit native-editor attachment and reports editor state.
- [x] Reads during native drafts/dialogs use committed scene data; writes are guarded while the UI is busy.

See [Agent API](AGENT_API.md), [Agent snapshots](AGENT_SNAPSHOTS.md), and
[Project packaging](PROJECT_PACKAGING.md).

## Gates still open before a supported public alpha

- [ ] Exercise real Windows pointer and keyboard input for startup, preset selection, modeling, cancel, failed save, and reopen flows. The conservative `tools/verify_native_os_input.py` helper and [native OS-input evidence guide](NATIVE_OS_INPUT.md) record ordered preflight/dispatch attempts; the 13 tests in `python/tests/test_native_os_input_tool.py` preserve partial evidence and conservative acceptance guards. Synthetic egui events and GPU smoke do not prove OS delivery.
- [ ] Conduct expert workflow reviews with experienced Max, Maya, and Blender users and record high-severity friction fixes.
- [ ] Finish accessibility basics: keyboard focus traversal, visible focus, and screen-reader-friendly labels for core controls. Synthetic coverage includes properties/outliner/viewport actions and global polite status feedback without moving focus. [Accessibility status](ACCESSIBILITY.md) records the test boundary; the wider control audit and real NVDA/Narrator acceptance remain open.
- [ ] Define the supported Windows version, GPU baseline, update policy, and issue/support process. [Candidate support policy](SUPPORT_POLICY.md) and decision 0037 now record the tested host, compatibility, manual updates/rollback, and report requirements. Minimum hardware/OS, public contacts, and the supported alpha promise remain open.
- [ ] Meet the startup, interaction/edit, inspection, save responsiveness, and render-startup targets. V12 exact-app scripted reports record empty/default startup **795.7039 ms / 803.7071 ms**, dense cold **911.7150 ms**, warm **32.0132 ms**, orbit **30.8326 ms**, preview **253.3914 ms**, Apply **810.8270 ms**, Save **996.3381 ms**, and render **34.9010 ms** (medians where repeated). The ordinary-release component median is **343.2042 ms**. The 100 ms committed-edit, OS-input/FPS, reader, interactive/cache-qualified startup, and responsiveness gates remain open; see the V12 progress record.
- [ ] Publish a clean versioned package with known limitations and sample projects after the above gates pass.

## Next milestone: responsive edits and native acceptance

This is the immediate engineering sequence within the open alpha gates above.
Keep each result tied to its exact binary, fixture, host, and input method.

The historical v6 package includes v6 source-state evidence, identified by CLI
SHA-256 `1b3cab1d7073eddeac8762f206399be7286f9a35e2cae5efbfcc77ea3162a62a`
and native app SHA-256
`84ad4e1b06affeb251753cc0667cb920dd4eb2d0d771a0d8e516bc67a8dfd987`.
Its archive and fresh verification report are recorded above. V5b/v5 remain
prior packages; v4 remains the earlier responsive baseline. The historical records
are `artifacts/alpha-performance-after-v6-20261029.json`,
`artifacts/alpha-performance-comparison-v6-20261029.json`, and
`artifacts/single-dense-mesh-transform-opt-20261029.json`.

- [x] Break down committed dense-edit time into command execution, validation,
  history snapshots, journal recording, and digest calculation using the
  existing single 103,041-vertex fixture. The opt-in stage record is
  `artifacts/single-dense-mesh-stage-breakdown-20261029.json`; validation and
  content-digest costs are the dominant measured stages.
- [x] Reduce the dominant transaction cost while preserving failed-command
  rollback, dry runs, undo/redo branches, selection, revision guards, journal
  replay, and save/reopen digests. V12 candidate ownership records **401.5758
  ms → 343.2042 ms** on the 103,041-vertex fixture with all recorded
  preservation checks passing. The descriptive 14.54% reduction and exact
  executables are indexed in
  `artifacts/cache-transfer-comparison-candidate-ownership-20261031.json`.
  The 100 ms common-edit target remains open.
- [ ] Complete native performance acceptance for startup, viewport interaction,
  edit previews, save responsiveness, and render startup. V12 records exact-app
  empty/default startup and dense scripted stages; real input latency,
  presentation FPS, interactive/cache-qualified startup, and passing budgets
  remain unverified.
- [ ] Complete the keyboard and semantic-label audit for operation, primitive,
  and properties panels, including reaching Apply/Cancel, error feedback, and
  returning focus after dialogs. V12 adds focus ownership, popup-first Escape,
  stable live feedback, and parent shortcut guards. Generic current-pass
  opener validation, the wider control audit, and real reader traversal remain
  open.
- [ ] Record real Windows pointer/keyboard delivery for the prop, handle, and
  chair exercises in Max, Blender, and Maya profiles, including cancellation,
  failed Save, reopen, and human/agent draft conflicts. The helper and guide
  now make delivery attempts auditable, but the 13 Python regression tests only
  preserve the conservative open-gate behavior. Synthetic egui or bridge
  commands remain separate evidence.
- [ ] Record native NVDA/Narrator traversal and announcements, then conduct
  the ten-minute expert workflow reviews and fix high-severity findings.
- [ ] Set the minimum supported Windows/GPU configuration and public support
  process from tested evidence, then build and fresh-verify the next package
  from a path containing spaces. Publication follows the release gates.

## Additional open roadmap work

Booleans, Knife/Connect/Quadrangulate, a full UV editor and unwrap/packing,
named animation clips/actions, a full dope sheet, complete glTF round trips,
normal/height/transmission maps, GPU environment/IBL and reflection parity,
device-loss recovery, and remote transport remain roadmap work. These items
have not been marked complete; the original first-release promise and the
roadmap's acceptance requirements remain in scope.

## Validation commands

Run final checks sequentially on Windows to avoid exhausting linker memory:

```powershell
cargo test --workspace --locked -j 2
cargo clippy --workspace --all-targets --locked -j 2 -- -D warnings
cargo build --workspace --release --locked -j 2
$env:PYTHONPATH = "python"
$env:EZEE_BINARY = "G:\DEV\EZEE_3D\target\release\ezee.exe"
python -m unittest discover -s python/tests -v
python tools/generate_commands.py --binary target/release/ezee.exe --check
```
The verified V14 package is `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v14-verified-20261031.zip`; fresh extraction authority is `artifacts/verify alpha responsive-v14-verified 20261031/verification.json`. Native OS input, NVDA/Narrator and expert review, presentation FPS, qualified responsiveness, support/publication, Boolean, sustained-fuzzing, and public-alpha gates remain open.
