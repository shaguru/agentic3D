# Roadmap evidence audit

## Live Booleans, edge snapping and saved snap preferences — 2026-11-11

The integrated final source passes **315 broad core tests across 20 suites**,
followed by overlapping final library/transform/Freeze runs of **144/10/16**.
Native tests pass **449 / 24 ignored**; Python passes **409 / two skipped**
separately against debug and release. Formatting, generated API parity, both
workspace builds, eight native workflows per configuration and actual native
Python bridge edits pass. Release captures were inspected. Twelve legacy
comparisons preserve glTF/GLB/PNG bytes, complete render metadata, scene,
evaluations and history. Schema **22**, registry **112/59/171**.

One portable package passes fresh extraction: **716 unchanged files**, both
executable hashes, **26 sample hashes**, **18 journals / 218 entries**, both
examples, eight shipped Boolean SDK tests, snapshot parity, launchers/help,
eight native workflows and actual shared native Python bridge edits. Extracted
captures were inspected and workspace binaries match. The existing
export/grid/morph package is retained as fallback. Final evidence is
`artifacts/validation-boolean-edge-prefs-20261111.json`; details are in the
[release gate](acceptance/RELEASE_GATE_20261111_BOOLEAN_EDGE_PREFS_REPORT.md).
Runtime engineering checks and explicit unsupported-contact rejection do not
constitute a formal numerical certificate. Synthetic native controllers and
live agent access do not establish OS-input, screen-reader or expert acceptance.

## Native export, absolute grid snapping and editable morph import — 2026-11-11

Source and release runtime checks pass: **94 focused core**, **413 native /
24 ignored**, **401 Python / two skipped** independently against debug and
release, generated API parity and formatting. Both builds, seven native
workflows per configuration, release sample generation and legacy glTF/PNG/
metadata byte parity pass. Release captures were inspected. Schema **22**,
registry **111/58/169**. The `20261111-export-grid-morph` package passes fresh
extraction: **695 files**, both executable hashes, **17 sample hashes**,
**17 journals / 213 entries**, examples, SDK/CLI parity, four help launchers,
seven native workflows and getting-started help. Captures were inspected and
workspace executables match. One Windows canonical-path comparison in the
verifier was repaired without changing the package; the initial failure is
retained, and the same extraction was reused. Final evidence is
`artifacts/validation-export-grid-morph-20261111.json`; current
authority is [progress](PROGRESS.md) and the
[release gate](acceptance/RELEASE_GATE_20261111_EXPORT_GRID_MORPH_REPORT.md).

Acceptance boundaries remain explicit: synthetic native workflows establish
controller behavior; actual Windows input, NVDA/Narrator, expert preset review,
reference performance, broader platform/GPU coverage and public-alpha gates
remain open. Additive POSITION targets use documented float32 precision guards;
legacy morph-normal exports do not become generally reimportable.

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

## Current verification — GLB, selective transforms, Repeat Last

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

## Current source — intersecting Knife, planar Move, explicit OBJ conversion

The three implementation lanes are integrated, released and freshly verified.
Focused core checks pass **196 / one ignored**, full native **361 / 24 ignored**,
and all seven debug executable workflows. Captures were inspected. Formatting
and generated API parity pass. A disabled OBJ number field that trapped Tab
focus is fixed with a five-case keyboard regression; obsolete tests and mock
protocol descriptions are updated. Registry **109/57/166**, schema **22**.
Release compilation, full release-backed Python **375 / two skipped**, all
seven release native workflows, both SDK examples, and generated API parity
pass. Release captures were inspected. The `20261111-knife-planar-obj` package
passes fresh extraction: both binary hashes, new demos/launchers, both SDK
examples, all thirteen journals (154 entries), assets, agent snapshot equality,
three native workflows, and getting-started help. Captures were inspected;
workspace-root executables match. Final authority:
`artifacts/validation-knife-planar-obj-20261111.json` and
`acceptance/RELEASE_GATE_20261111_KNIFE_PLANAR_OBJ_REPORT.md`.

## Current verification — conformal UVs, timeline gestures, native render jobs

The new source milestone is implemented and verified. Its
focused core suite passes **228/228**, full native **349 / 24 ignored**, real
GPU resource replacement **1/1**, and release-backed Python **366 / two skipped**.
Three new executable workflows and four neighboring smokes pass. Registry
**109/57/166**, schema **22**. The `20261111-conformal-drag-render-jobs` package
passes fresh extraction: both executable hashes, three new demos/copied
artifacts, all eleven bundled journals (147 entries), assets, agent snapshot,
native workflows, and getting-started help. Extracted captures were inspected;
workspace-root executables match. Final authority is
`artifacts/validation-conformal-drag-render-20261111.json` and
`acceptance/RELEASE_GATE_20261111_CONFORMAL_DRAG_RENDER_REPORT.md`.
The overall roadmap remains active; native OS input, reader/expert acceptance,
reference performance, and remaining feature/public-alpha gates remain open.

## Previous verified milestone — Knife, key scaling, and DoF — 2026-11-11

The current source adds convex source-boundary Knife paths, selected-key time
scaling/reversal, and deterministic camera depth of field. Focused core checks
pass **244 tests / one ignored**, full native **332 passed / 24 ignored**, and
real GPU **11/11**, and release-backed Python **363 / two skipped**. Registry
**108/57/165**, schema **22**. Final native workflows/captures and ten regenerated
examples pass. The `20261111-knife-scale-dof` package passes fresh extraction:
both executable hashes, schema/registry, three new samples/launchers, all ten
bundled journal replays, agent snapshot, native smokes, and getting-started
help. Extracted captures were inspected; workspace-root binaries match.
Earlier packages retain their historical evidence. The new report is
`acceptance/RELEASE_GATE_20261111_KNIFE_SCALE_DOF_REPORT.md`.
Current authority is [Progress](PROGRESS.md); dated entries below retain their
historical source/build counts and qualification boundaries.

The fresh Windows observation retry exposes full named editor controls for the
preceding package. Two captures still time out, no input was sent, and no reader
speech was verified. Real OS-input workflows, expert preset review,
NVDA/Narrator, reference performance, broader Boolean qualification, and the
remaining original feature/public-alpha gates stay open. Additional UV sets,
persisted seams, curved UV flattening, broader Knife cutting, clips, morph import,
refraction/HDR lighting, and additional modifiers also remain open.

## V14 responsive-edit and native-acceptance preparation — 2026-10-31

The new partial validator is limited to the Scene disposable candidate path;
public Object transforms still perform full validation. Release evidence on the
103,041-vertex fixture records **349.2560 ms → 145.1838 ms** for committed
component transforms (58.4305% descriptive reduction) and preserves topology,
selection, digest, undo, and save/reopen behavior. The 100 ms gate remains open.
Modifier-stack controls now carry contextual semantic names, Mirror axis labels,
and visible focus. The V14 acceptance template is
[here](acceptance/V14_NATIVE_HUMAN_AGENT_CHECKLIST.md). Real Windows input,
reader/expert, FPS, support, Boolean, sustained-fuzzing, and public-alpha gates
remain open.


This is an evidence index, not a product-completion percentage. V13 is the
current source integration; V12 and earlier packages retain their historical
build/acceptance records.

## V13 source integration — 2026-10-31

V13 replaces repeated mesh-validation lookups with pass-local maps and sets,
a shared visited array, compact fan counts, and a max-ID allocator observation.
No persistent cache or schema change is introduced. Source-order diagnostics
remain stable, including lowest-invalid-vertex and directed-edge errors. Two
new cases in the eight-test `validation_index` suite cover near-`u64::MAX` IDs
and sparse/reversed diagnostic cases. See [decision 0042](decisions/0042-pass-local-validation-indexes.md).

The loopback bridge owns per-client event subscriptions and writer threads
with RAII cleanup across malformed UTF-8, disconnect, and write failure. Two
real loopback tests cover two-client draft/dialog guards, dry runs, stale-
revision recovery, rediscovery, commit, undo/redo, and replay. Native
accessibility adds named outliner visibility, shape controls, and material
focus outlines. Focused shape `ArrowUp` retains focus after warmup.

Final validation passes **586 Rust tests / 0 failed / 13 ignored**, including
**195 native-app / 10 ignored**, and exact-release Python **228 cases: 227
passed / 1 opt-in native skipped**. Workspace log SHA-256 is
`f5689d4739ba5cccddd1f75de7409c6af74c3790f66afa7824463ae07f54c4b3`; Clippy
log SHA-256 is
`c97aa59bc37fdd14634d11c1a138d950a5048cb4fa188f054e2123d0cb0b9170`.
Release CLI/app hashes are
`71dcf5103e595ced3a2e58ed8e6b3d4ec97093de0f20e4622754c6477240da20` /
`96b2d0913938cb5594826b18c4b12c484c301b0ff8bd643808543e7c276872f6`.

The dense validation-index comparison preserves all recorded checks at
**343.1921 ms → 338.5902 ms** (1.3409% descriptive reduction) and undo
**534.8 ms → 531.2498 ms**. Isolated validation varies **214.9738 ms →
218.6811 ms**, so no isolated speedup is claimed. V12-to-V13 headless configuration and normalized
contracts are equal; source/viewport/snapshot medians are **99.7441 / 235.9000 /
121.8975 ms**, with roughly 43–49% descriptive reductions versus V12. Native
empty/default startup is **705.7920 / 851.0122 ms**; default cold/warm/orbit /
preview/Apply/Save/render are **1023.9111 / 36.0632 / 34.0861 / 246.7829 /
807.3992 / 1102.8627 / 28.4010 ms**. Scripted native calls retain exclusions
for OS input, presentation FPS, reader acceptance, and cache qualification.
The pre-change
native retry sent zero input packets and is not future acceptance evidence. V12
and earlier package records below remain immutable. Native input, reader/expert,
FPS, qualified performance, support, publication, Boolean, and sustained-fuzzing
gates remain open.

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

[Progress](PROGRESS.md#v12-source-integration--2026-10-31) records candidate
component-transform ownership, atomic public-object rollback, conditional
shape-target indexing, and the integrated accessibility/evidence/topology
tracks. The earlier baseline records **572 Rust / 227 default-debug Python
passed**; final V12 records **581 Rust tests / 13 ignored**, including **192
native-app / 10 ignored**, and exact-release Python **228 cases: 227 passed /
1 opt-in native skipped**. Formatting, strict Clippy, generated references, and
release compilation pass.

[Decision 0041](decisions/0041-candidate-component-transform-ownership.md)
defines the ownership boundary. The ordinary-release dense component
comparison measures **401.5758 ms → 343.2042 ms**, preserving all recorded
contracts while retaining the open 100 ms target. Current-harness headless
reports preserve exact release CLI/harness identity and equal normalized
contracts. Exact-app native-v2 reports measure empty/default startup
**795.7039 ms / 803.7071 ms**, preserving all five checks; the calls remain
scripted and do not establish OS-input, reader, presentation FPS,
interactive/cache-qualified startup, or responsiveness acceptance.

Primitive/Operation focus ownership, popup-first Escape, stable live feedback,
and the parent shortcut guard are covered by **8 primitive / 38 operation**
direct panel cases plus Import/Diagnostics regressions. Generic current-pass
opener validation and real reader traversal remain open. The failed native
capture sent no keys/clicks and identifies a pre-follow-up app. Seeded topology
coverage remains bounded; Boolean and sustained fuzzing remain open. The V12
package and external extraction authority are indexed in Progress without a
success preclaim. V11b and earlier package history stays immutable. Broad
dialog, reader/expert, input, FPS, qualified performance, support, and
public-alpha gates remain open.

## V11b source integration — 2026-10-31

[Progress](PROGRESS.md#v11b-source-integration--2026-10-31) records the final
palette-focus regression, exact binaries/native reports, and external package
authority. Validation explicitly combines unchanged V11 core/CLI evidence with
the final app run: **562 passed / 13 ignored** in aggregate, including **177
final-app / 10 ignored**; Python remains **215 passed / 1 skipped** out of 216.
Final formatting, Clippy, generated references, and release compilation pass.
The external extraction result is not preclaimed. Broader focus, reader, input,
FPS, qualified performance, and public-alpha gates remain open.

## V11 source integration — 2026-10-31

[Progress](PROGRESS.md#v11-source-integration--2026-10-31) is the central record
for the completed primitive keyboard/focus fixes, stable modeling-error alerts,
native benchmark-v2 empty startup, and generated topology invariants. Final
source validation passes 561 Rust tests / 13 ignored (176 native-app / 10
ignored) and 216 Python cases (215 passed / 1 opt-in native skipped); formatting,
strict Clippy, generated references, and release compilation pass. Exact V11
CLI/app hashes and native reports are indexed there. The V11 package and
external extraction record are named there; the external record is authoritative
and its result is not preclaimed. Boolean/property coverage, sustained fuzzing,
native keyboard/reader acceptance, presentation FPS, qualified startup budgets,
expert reviews, and public-alpha gates remain open.

## V10 source integration — 2026-10-31

[Progress](PROGRESS.md#v10-source-integration--2026-10-31) indexes the historical
v10 package, source validation, and external extraction requirements. The
ordinary release cache-transfer comparison at
`artifacts/cache-transfer-comparison-20261031.json` records **376.7154 ms**
against preserved v9b **560.3352 ms** (descriptive **32.77%** reduction) while
preserving exact topology, selection, undo, and save/reopen checks. The 100 ms
budget and broader native responsiveness acceptance remain open.

The status line now exposes a stable polite live region, and the native-input
recorder retains ordered/partial delivery evidence with process/foreground
guards. Focused validation passes 22 core, 13 helper, and two status cases.
Final-source workspace validation passes 551 Rust tests / 13 ignored, including
171 native-app tests / 10 ignored. The final-release CLI passes 213 Python
cases: 212 passed / 1 opt-in native skipped. Formatting, strict Clippy,
generated references, and release compilation pass. Progress indexes exact
binary hashes, final-release headless/native measurements, and the external
fresh-package acceptance record; the latter remains the extraction authority.
The unsuccessful computer-use retry is
`artifacts/native-cua-attempt-v9b-20261031.json`: capture timed out, only window
chrome was exposed, and no OS key/click or semantic workflow was observed.
These changes close no native-input, reader, expert, FPS, or public-alpha gate.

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

## Historical verified v9 package — 2026-10-31

The verified development artifact is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v9-20261031.zip`. Its adjacent
`.zip.sha256` identifies the archive; internal `BUILD_INFO.json` identifies the
binaries. CLI SHA-256 is
`8d39674e778a757129903dd54ac71abc992db68f5966b8b7e6807d1aa9ef4230`; app SHA-256 is
`7d803b68db6f6556a7b4b946cc0cac275aedb974e32313922b519ab17dbaecf4`.
Fresh extraction at
`artifacts/verify alpha responsive-v9 20261031/verification.json` verifies schema
21, registry 92/51/143, the packaged Python example, and false public-alpha gates.
Separately, the source Python suite ran 204 cases: 203 passed and one opt-in
native case skipped. V9's digest-contract, command-log, component-transform,
and OS-input-helper focused suites pass 9, 7, 5, and 7 cases respectively.

Raw reports are `artifacts/native-performance-v9-20261030.json` (native run on
2026-10-31; filename retained),
`artifacts/alpha-performance-after-v9-20261030.json`, and
`artifacts/alpha-performance-comparison-v9-20261030.json`. The native report
records Apply 1,128.2191 ms and Save stage 998.1142 ms while preserving the
explicit scripted-input evidence boundary. The headless comparison retains
`contract_equal: true`; it does not close a latency gate.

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
`artifacts/alpha-performance-comparison-v8-20261030.json`. V8c extraction is
`artifacts/verify alpha responsive-v8c 20261030/verification.json`. These records
belong to the v8 binaries; all public-alpha gates remain open.

## Historical v6/v6d evidence

The historical v6 package is `ezee-3d-0.1.0-dev-alpha-responsive-v6-20261029`
(archive SHA-256 `c974655e39860b33fb73ceb3d0016f454cc7db00486d867b51154d93ebc97248`).
V6d keeps the same binaries and v6 source metrics.

The historical v6d packaged artifact is
`artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v6d-20261029.zip`, 29,605,412 bytes,
archive SHA-256
`f30b74bf98865c4cb84ae2367350c162a92ea92e6cc264973520c9140a8ff530`.
Its packaged CLI SHA-256 is
`1b3cab1d7073eddeac8762f206399be7286f9a35e2cae5efbfcc77ea3162a62a` and native
app SHA-256 is `84ad4e1b06affeb251753cc0667cb920dd4eb2d0d771a0d8e516bc67a8dfd987`.
Fresh-extraction verification is
`artifacts/verify alpha responsive-v6d 20261029/verification.json`. It verifies
binary hashes, schema 21, the 92-command/51-action registry, sample projects,
SDK/CLI snapshot parity, native snapshot state preservation, the guide launcher,
and bundled support/accessibility/performance evidence. It reports
`public_alpha_gates_complete: false`; this is a development package.

Historical packages remain available as
`ezee-3d-0.1.0-dev-alpha-responsive-v6b-20261029` and
`ezee-3d-0.1.0-dev-alpha-responsive-v6c-20261029`. V6d includes the latest
`tools/verify_native_os_input.py` helper; input dispatch remains separate from
observed workflow acceptance, so the native-input gate stays open.

The historical v6 records are `artifacts/alpha-performance-after-v6-20261029.json`,
`artifacts/alpha-performance-comparison-v6-20261029.json`, and
`artifacts/single-dense-mesh-transform-opt-20261029.json`. The comparison reports
`contract_equal: true` and retains normalized contract hash
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
V5b/v5 remain prior packages/source evidence; v4 remains the earlier responsive
baseline with its separate native viewport record. Their historical identities
and measurements remain in `docs/PROGRESS.md` and `docs/PERFORMANCE.md`.

The recorded **v6d packaged-source validation**, retained as immutable historical evidence, is:

- Rust workspace: 521 passed, 13 ignored; native-app: 154 passed, 10 ignored.
  Formatting, strict workspace Clippy, release build, and generated-reference
  freshness passed.
- Python suite: 186 cases, 185 passed and one opt-in native case skipped.
- Accessibility: AccessKit names/focus coverage now includes properties,
  outliner, and viewport actions; the synthetic
  `properties_and_viewport_action_controls_publish_names_and_focus` regression
  passed. Windows input and NVDA/Narrator workflow acceptance remain open.
- Native GPU: packaged snapshot/guide smoke and bridge checks passed on the
  RTX 3090 Ti/Vulkan host. GPU process success does not prove Windows input.
- Public contract: schema 21, readable schemas 1–21, 92 scene commands,
  51 native actions, and 143 combined registry entries.

## Delivered boundary

The evidence above and the linked feature records establish these delivered areas:

- Native scene editing with four primitives, component selection/transforms,
  extrude, inset, loop cut/slide, supported bevel, weld, bridge,
  fill/triangulate/dissolve, detach/attach, and freeze/reset.
- Eight non-destructive modifiers: Bevel, Mirror, Array, Solidify, Subdivision,
  Weighted Normal, XForm, and Simple Deform.
- PBR base-color/metallic/roughness/emission/AO, UV0 and project-relative image
  assets, deterministic CPU PNG still/range rendering, and four light presets.
- Transform, shape-key, and bounded typed modifier/material property animation;
  native target editing and a compact keyframe editor.
- glTF supported-subset import/export, compatible named morph/weight export,
  managed base-color image import/export, OBJ/MTL convenience import, and
  checksummed project packs. Morph import and full native round-tripping remain
  unsupported.
- Four session keymap profiles (3ds Max, Blender, Maya, EZEE), first-launch
  profile selection, editable per-profile overrides, native action palette and
  context menu, getting-started guide, Max/Blender/Maya transition references,
  autosave/recovery, and document draft guards.
- Headless and live-editor automation through JSON-RPC, CLI, sync/async Python,
  MCP, journals, render jobs, cancellation/progress, generated typed wrappers,
  registry discovery, compact scene summaries, and bounded wireframe snapshots.

Primary references are `docs/PROGRESS.md`, `docs/AGENT_API.md`,
`docs/INTERCHANGE.md`, `docs/AGENT_SNAPSHOTS.md`, and the decision records through
0041. Historical milestone entries in `docs/PROGRESS.md` retain their original
counts; use the latest artifact entry and this audit for the current state.

## Remaining release gates

These items remain intentionally open because the current evidence does not prove
them:

- [ ] Real Windows pointer/keyboard automation for the complete prop/handle/chair
  workflow in Max, Blender, and Maya profiles, including operation cancellation,
  failed-save recovery, and mixed human/agent draft conflicts. The new
  `tools/verify_native_os_input.py` helper, `docs/NATIVE_OS_INPUT.md`, and the
  13 tests in `python/tests/test_native_os_input_tool.py` make ordered preflight,
  guarded dispatch, and partial error evidence auditable, but do not establish semantic workflow
  acceptance.
- [x] In-app guide and profile onboarding smoke across all four profiles,
  including override and unbound shortcut rows, with committed state/history
  preservation. This verifies the guide path and synthetic egui layer; it is
  separate from OS-input acceptance. See
  `artifacts/human-ready-profiles/verification.json`.
- [ ] Keyboard focus traversal, screen-reader labels, and an accessibility pass
  on core controls. AccessKit/tree and keyboard-focus regressions now pass for
  the toolbar/project/timeline/Help/palette foundation and the latest
  properties/outliner/viewport action controls. The new
  `properties_and_viewport_action_controls_publish_names_and_focus` regression
  and two polite-status/focus regressions pass; the wider control audit and real Windows/NVDA/Narrator acceptance
  remain open. See
  [Accessibility status](ACCESSIBILITY.md).
- [ ] Expert ten-minute workflow review with experienced Max, Maya, and Blender
  users, with high-severity friction fixes recorded.
- [ ] Reference-machine performance acceptance for startup, 100k-triangle
  viewport interaction, 100k-vertex edits, inspection, save responsiveness,
  and render startup. V12 exact-app scripted reports and headless contracts
  are indexed above; the ordinary-release component median remains **343.2042
  ms**, above 100 ms. Real input latency, presentation FPS, reader acceptance,
  interactive/cache-qualified startup, and the remaining responsiveness
  budgets remain unverified.
- [ ] Supported compatibility/versioning policy and publication of a versioned
  alpha package with known limitations, sample projects, diagnostics, and
  reproducible issue-report instructions. [Candidate support policy](SUPPORT_POLICY.md)
  records the tested configuration, runtime compatibility, updates/rollback,
  and issue-report requirements; minimum OS/GPU and public distribution/support
  commitments still require evidence and decisions.

## Intentionally deferred product work

Broader concave/saddle bevel and global intersection repair, booleans,
Knife/Connect/Quadrangulate, a full UV/seam/packing editor and extra UV sets,
animation clips/actions, morph import, full glTF/material round-tripping, GPU
IBL/reflection parity, device-loss recovery, advanced render backends, embedded
Python, and remote transport are still future roadmap work. Leaving these boxes
unchecked is deliberate and does not contradict the delivered development slice.
The verified V14 package is `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v14-verified-20261031.zip`; fresh extraction authority is `artifacts/verify alpha responsive-v14-verified 20261031/verification.json`. Native input, reader/expert, FPS, qualified performance, support, publication, Boolean, and sustained-fuzzing gates remain open.
