# Performance measurement boundary

See the [December 8 full scene-inspection benchmark](../benchmarks/README.md#full-scene-inspection) for post-edit and repeated reads on the reference release. Its 200 ms target concerns the public query, not native frame timing.

## V15 exact state-hash reuse — 2026-11-01

The disposable Scene transaction now memoizes the exact typed state hash behind
a metadata key covering schema/project identity, revision, signed frame and
render/animation settings, and all allocation watermarks. Mutation and history
transitions invalidate the cache; a successful candidate commit transfers it.
The hash algorithm and journal bytes are unchanged.

On the same release dense 103,041-vertex / 204,800-triangle fixture, the
instrumented V14 baseline measured a **142.9664 ms** committed-transform median;
V15 measured **120.9598 ms** (a descriptive **15.39% reduction**). Warm
pre-state hashing was **0.0054 ms** median after the first sample, while the
first sample remained a cold full hash. The ordinary release run measured
**125.7964 ms**. The 100 ms target remains open. The benchmark is three samples
on one Windows x64 host and does not establish a portable latency budget,
native input latency, or viewport FPS.

All topology, unselected positions, selection, digest, undo, and save/reopen
checks passed. Full benchmark records are
`artifacts/dense-v15-after-instrumented-20261101.json` and
`artifacts/single-dense-mesh-v15-state-cache-20261101.json`.

## V14 affected-face validation — 2026-10-31

The Scene component-transform candidate begins as a fully validated mesh, so
its position-only path now checks finite changed vertices and geometry only on
faces touching those vertices. The public Object API remains full-validation and
atomic. On the same sparse/reversed 103,041-vertex / 204,800-triangle fixture,
release command median is **349.2560 ms → 145.1838 ms** (58.4305% descriptive
reduction), while undo is **527.5116 ms → 533.0864 ms** and the public Object
kernel remains full-validation. Exact topology, selection, digest, undo, and
save/reopen checks pass. See
`artifacts/single-dense-mesh-v14-partial-validation-comparison-20261031.json`.
The 100 ms target is not met; three samples are descriptive and do not establish
an acceptance budget. Native input, presentation FPS, and interactive
responsiveness remain unverified.


`tools/benchmark_alpha.py` measures the current release through the public
Python SDK and headless `ezee serve` process. It is a repeatable baseline for
the alpha support decision, not a product FPS claim.

## V13 validation indexes and bridge lifecycle — 2026-10-31

V13 changes validation allocation behavior without a persistent mesh cache.
Position and directed-edge maps, component/corner membership, incident counts,
and fan visitation are pass-local. A max-ID check handles sparse IDs near
`u64::MAX` without dense allocation. Source-order, lowest-invalid-vertex, and
directed-edge diagnostics remain compatible. Two new cases in the eight-test
`validation_index` suite cover allocator and diagnostic stability. See
[decision 0042](decisions/0042-pass-local-validation-indexes.md).

The native bridge cleans per-client event subscriptions and writer threads
through RAII on malformed input, disconnect, and write failure. Two loopback
regressions exercise two-client draft/dialog guards, dry runs, stale revisions,
rediscovery, commit, undo/redo, and replay. Final source validation passes
**586 Rust tests / 0 failed / 13 ignored**, including **195 native-app tests /
10 ignored**. Release CLI/app hashes are
`71dcf5103e595ced3a2e58ed8e6b3d4ec97093de0f20e4622754c6477240da20` /
`96b2d0913938cb5594826b18c4b12c484c301b0ff8bd643808543e7c276872f6`.

The release-bound dense validation-index comparison records command
**343.1921 ms → 338.5902 ms** (**1.3409% descriptive reduction**) and undo
**534.8 ms → 531.2498 ms** on the 103,041-vertex / 204,800-triangle fixture.
Reports are `artifacts/dense-validation-index-before-v13-20261031.json` (SHA-256
`0e2c69db41ab05a3c8d50ccbc419f42329efe2cea17ba8c84e53f14cdb3e840b`) and
`artifacts/dense-validation-index-after-v13-20261031.json` (SHA-256
`852248f76b3636124ea2a179d76d740381585a151d9ca2366c9f7d44424cd8fd`). All
recorded preservation checks pass. The isolated validation stage varies
**214.9738 ms → 218.6811 ms**, a small descriptive increase; no isolated
validation speedup is claimed. The 100 ms target remains open.

The V12-to-V13 headless comparison uses the V12 after report as its baseline
and has compatible configuration and equal
normalized contracts. Comparison SHA-256 is
`9f99c8a15a682a21fd4998d3938cf18b0c3f31f42ee5365ecf0c7269568c3b0a`; V13
report SHA-256 is
`1987ff43e808563c292b19192a99e096e7d07c505c688c130b2ec94042e4d6d3`, with
harness `62fe3575999470f4cd6d89332d86eb0027d932e818967d2f442b69c7632f80d5`.
Medians: lifecycle **6.5291 ms**, dense build **1020.5972 ms**, source
**99.7441 ms**, viewport **235.9000 ms**, snapshot **121.8975 ms**, Bevel add
**1023.7125 ms**, evaluation **0.8516 ms**, Save **828.4144 ms**, render
**31.1681 ms**. Source/viewport/snapshot reductions are roughly 43–49% versus
V12 and descriptive only; this harness does not measure committed component
edits. All acceptance flags remain false.

Exact-app native-v2 reports bind the V13 app. Empty startup is **705.7920 ms**
from `artifacts/native-performance-v13-empty-20261031.json` (SHA-256
`da688b2d7a3977b426fd86da6bc3a9b86a746832784fed69a5b366cfaba6881`); default
startup is **851.0122 ms** from
`artifacts/native-performance-v13-default-20261031.json` (SHA-256
`09c411a07b88265ac2a7bea0a2bb176dd2c97f01c7e884eb8dfed978275626d1`). The
default report records cold **1023.9111 ms**, warm **36.0632 ms**, orbit
**34.0861 ms**, preview **246.7829 ms**, Apply **807.3992 ms**, Save
**1102.8627 ms**, and render **28.4010 ms**; both reports pass all five
preservation checks. These scripted timers exclude OS input, presentation FPS,
reader acceptance, and cache qualification.
Native input, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit gate, save
responsiveness, and public-alpha acceptance remain open. V12 and earlier
performance records retain their exact executable identities and historical
scope.


Dense comparison authority is
`artifacts/dense-validation-index-comparison-v13-20261031.json` (SHA-256
`dc832dd568fa6094325b8cd74c9639d46f48d22a23e0a88d44e1cd612d812efd`).

Final V13 package verification passed for `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Fresh extraction authority is
`artifacts/verify alpha responsive-v13-verified 20261031/verification.json`. The earlier v13-final archive is preserved as an intermediate historical package.
The verification matched the packaged CLI/app binary hashes, schema 21, registry
(92 commands, 51 native actions, 143 entries), packaged Python workflow, sample
assets, launchers, and human-guide documentation. Public-alpha acceptance is
still false: native OS input, NVDA/Narrator and expert review, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit target, save
responsiveness, support/publication policy, Boolean coverage, and sustained
fuzzing remain open.

## V12 candidate ownership and evidence validation — 2026-10-31

Scene candidates own component-transform rollback, avoiding a second
mesh/shape-key clone while the public Object wrapper retains atomic failure
behavior. The validator builds a source-vertex membership index only when
shape targets contain authored vertices. [Decision 0041](decisions/0041-candidate-component-transform-ownership.md)
records the preserved validation and compatibility boundary.

`artifacts/cache-transfer-comparison-candidate-ownership-20261031.json`
binds ordinary-release executable identities and the sparse/reversed
103,041-vertex / 204,800-triangle fixture. Three samples per executable record
committed-transform medians **401.5758 ms → 343.2042 ms**, a descriptive
**14.54%** reduction, and undo **570.2354 ms → 529.9026 ms**. Topology,
unselected positions, selection, undo, and save/reopen checks pass. Stage
instrumentation is disabled; zero stage fields are not timings. Native
preview/input/FPS and other edits remain separate, and the **100 ms gate stays
open**.

The current harness/comparator validate measurement inventory, raw statistics,
dense plane-grid counts, acceptance boundaries, and binary/harness identity
before and after runs. The exact-release comparison uses CLI
`fa457f7963246e25bec808b8bd1c915721e6380a7afefded0107382e38eb98d0` and
harness `62fe3575999470f4cd6d89332d86eb0027d932e818967d2f442b69c7632f80d5`
on 24 planes with 101,400 vertices and 196,608 triangles. Compatible
configuration and normalized contract equality pass at
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.

| Headless SDK operation | Current median |
|---|---:|
| Source summary | 194.8466 ms |
| Viewport summary | 432.0529 ms |
| Bounded source snapshot | 215.3497 ms |
| Dense project Save | 875.9120 ms |
| Small render startup/completion | 31.2756 ms |

Raw reports are `artifacts/alpha-performance-before-v12-20261031.json` and
`artifacts/alpha-performance-after-v12-20261031.json`; comparison is
`artifacts/alpha-performance-comparison-v12-20261031.json`. Candidate report
SHA-256 is `ec1d9dbeb7c8c868b40a90564ce52e5594737e6cc30bb491600693ca7adfefd6`;
comparison SHA-256 is
`fac8a7abfed3bb5a7e0db98faec5f69acef9daddcf6417e40f6b2915431b116e`.
The harness does not time committed single-mesh component edits. Three-sample
ratios are descriptive; native startup, input, reader, FPS, latency, and
public-alpha acceptance flags remain false.

The exact final app is
`98ccc514047dfd56c87f0502ac71439c6ffd3385afe63f8b098baea54608076b`.
`artifacts/native-performance-v12-empty-20261031.json` records pristine-empty
startup **795.7039 ms**; `artifacts/native-performance-v12-default-20261031.json`
records default startup **803.7071 ms** and dense cold **911.7150 ms** (one
sample each). Default medians over three samples are warm **32.0132 ms**,
scripted orbit **30.8326 ms**, numeric object preview **253.3914 ms**, Apply
**810.8270 ms**, Save **996.3381 ms**, and small render **34.9010 ms**. Both
reports pass all five preservation checks. Save/reopen parity is outside the
Save timer. Main-to-UI-layout/viewport-device completion excludes OS input,
compositor presentation, reader acceptance, and cache qualification. It does
not establish interactive startup or native responsiveness acceptance.
[Progress](PROGRESS.md#v12-source-integration--2026-10-31) holds exact report
hashes, final validation, and external package authority. V11b and earlier
metrics below retain their historical identities; package extraction is not
preclaimed.

## V11b final-app evidence — 2026-10-31

[Progress](PROGRESS.md#v11b-source-integration--2026-10-31) indexes the final app
hash and exact native-v2 reports. Empty/default startup is **707.1584 ms /
643.0484 ms** (one sample each); the default report records dense cold
**1,033.4936 ms**, warm **35.7759 ms**, orbit **32.6937 ms**, preview
**228.6503 ms**, Apply **826.2519 ms**, Save **1,025.2984 ms**, and render
**51.0137 ms** (medians where repeated). All five preservation checks pass.
These scripted measurements retain the same input/presentation/reader/cache/
interactive-startup exclusions and establish no speedup or passing budget.
V11 metrics below remain historical for their exact binary; V10 headless data
retains its vintage and unchanged CLI hash.

## V11 empty-scene startup probe — 2026-10-31

`tools/benchmark_native.py --startup-scene empty` selects a pristine empty
initial scene before the native app's first ordinary UI update. The default
mode remains `default_cube`; ordinary launches retain their cube. Native
benchmark schema v2 records exact startup geometry and
`default_cube_constructed`, and the launcher rejects mismatched scene metadata.

The timer covers main entry through first UI layout and viewport-device
completion. It excludes loader time before main, input delivery, compositor
presentation, and cache qualification. `empty_scene_startup_budget_verified`,
`interactive_startup_verified`, and `startup_cache_state_verified` remain false.
It adds a missing measurement path, not warm-cache interactive acceptance.
The exact V11 native reports record empty startup **634.8398 ms**, default-cube
startup **659.6163 ms**, dense cold **992.1808 ms**, warm **36.1880 ms**, orbit
**33.5115 ms**, preview **220.7977 ms**, Apply **807.1209 ms**, Save
**1,035.5614 ms**, and render **42.8065 ms**. Both reports pass all five
preservation checks while retaining false OS-input, presentation-FPS,
interactive-startup, cache-qualification, and public-alpha flags. Reader
acceptance is not established. The exact V11 native app hash is
`1d3135111829c93614f0f1ac59329d232e36a79b350d62deb85a664d99c35695`.
[Progress](PROGRESS.md#v11-source-integration--2026-10-31) is the central V11
validation and package record. The unchanged exact-hash CLI means the V10
headless report remains V10-vintage evidence; it is not a V11 speedup claim.

## V10 cache-ownership evidence — 2026-10-31

The narrow transform transaction transfers the already validated scene's
disposable canonical digest cache after pre-content/state capture. A uniquely
owned tree can be patched without cloning and dropping a second large tree;
`Arc::unwrap_or_clone` still isolates caches held by cloned scenes. Unsupported
patches fall back to rebuilding from typed scene data. Public digest bytes,
validation, history, journals, and schema remain unchanged; see
[decision 0040](decisions/0040-transform-digest-cache-ownership.md).

`artifacts/cache-transfer-comparison-20261031.json` indexes the ordinary
release reports and both executable SHA-256 values. The sparse/reversed
103,041-vertex / 204,800-triangle fixture translates one selected interior
vertex. Three samples per executable measured:

| Executable | Committed transform median |
|---|---:|
| Preserved v9b rerun | 560.3352 ms |
| V10 cache transfer | 376.7154 ms |

The descriptive reduction is **32.77%**. Both runs preserve exact topology,
unselected positions, selection, undo, and save/reopen digests. The after run
preceded the preserved baseline rerun in the same isolated session. No
`bench-internals` instrumentation, native UI, or headless RPC is included.
Three wall-clock samples do not establish statistical significance, other-edit
latency, or a broad acceptance pass; **the 100 ms target remains open**.

Raw reports are `artifacts/single-dense-mesh-v10-cache-transfer-before-20261031.json`
and `artifacts/single-dense-mesh-v10-cache-transfer-20261031.json`. Focused core
validation passes 22 tests, including a warm-cache shared-scene branch regression.
The component benchmark uses its own ordinary release test executable;
final-release CLI/native measurements below retain their separate binary
identities. Historical v9b timings retain their own build evidence.

## V10 final-release integration evidence — 2026-10-31

Final-source validation passes **551 Rust tests / 13 ignored**, including
**171 native-app tests / 10 ignored** (`artifacts/rust-v10-workspace.log`).
The final-release CLI passes **213 Python cases: 212 passed / 1 opt-in native
skipped** (`artifacts/python-v10-full.log`). Formatting, strict Clippy,
generated references, and release compilation pass (`artifacts/clippy-v10.log`
and `artifacts/release-v10.log`). Binary SHA-256 values are CLI
`98dc6112aece3691ce8a1c8903c01e0cfa3301f2d0df04f86b5f57e3db6f72e5`
and native app
`f33387c413929c3709244d3d9d8f271d2fb3fc5314be141d74ff5acf99c4ee76`.

The exact-CLI headless report is
`artifacts/alpha-performance-after-v10-20261031.json`. Its medians are:

| Headless SDK operation | Median |
|---|---:|
| Source summary | 211.9900 ms |
| Viewport summary | 506.4319 ms |
| Bounded source snapshot | 234.0320 ms |
| Dense project Save | 1,119.4531 ms |
| Small render startup/completion | 36.2993 ms |

`artifacts/alpha-performance-comparison-v10-20261031.json` reports
`contract_equal: true` at normalized hash
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
That comparison retains the historical v2 baseline; it is separate from the
matched v9b/cache-transfer comparison above. These three-sample wall-clock
records support no new broad speedup or passing-budget claim.

The exact-app report is `artifacts/native-performance-v10-20261031.json` on
Windows 10 / RTX 3090 Ti / Vulkan. Main entry through default-cube first
completion is **550.5201 ms**, distinct from the **5.5552 ms** first-update
stage. Dense cold completion is **973.3393 ms**. Startup/cold have one sample;
the remaining stages use three samples:

| Scripted native stage through viewport-device completion | Median |
|---|---:|
| Dense warm update | 33.5548 ms |
| Dense orbit | 33.2003 ms |
| Numeric object preview | 200.2189 ms |
| Object Apply | 810.2791 ms |
| Native Save | 1,132.5348 ms |
| Small native render | 45.7021 ms |

All five preview/Apply/undo/save/reopen/render preservation checks pass.
Save ends at viewport-device completion; reopen/digest parity is checked
outside that timer. These scripted object-transform stages exclude OS-input
delivery, egui GPU composition/presentation, application FPS, and reader
acceptance. They do not verify the empty-scene startup budget. The 100 ms
committed-edit target and broader responsiveness/public-alpha gates remain open.
The v10 package identity and external fresh-extraction requirements are in
[Progress](PROGRESS.md#v10-source-integration--2026-10-31).

## Historical v9b release evidence — 2026-10-31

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

Headless evidence is `artifacts/alpha-performance-after-v9b-20261031.json`;
`artifacts/alpha-performance-comparison-v9b-20261031.json` retains
`contract_equal: true` at `3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
Medians are source summary 193.6453 ms, viewport summary 441.8138 ms, bounded
snapshot 216.3959 ms, dense Save 2,636.2611 ms, and small render 369.7119 ms.
These are three-sample end-to-end measurements on the reference Windows 10 /
RTX 3090 Ti / Vulkan host. Dense Save and render are slower in this run than in
historical v9; the records support no end-to-end save-speedup claim.

The isolated save investigation is `artifacts/save-perf-investigation-20261031.json`,
with binary/source/fixture hashes and run isolation in
`artifacts/save-perf-investigation-20261031.metadata.json`. It uses six rotated
repeats on the same 71,028,607-byte fixture, validates each save, includes
`sync_all`, and compares new-path writes without backup copying. Scene open,
post-write byte hashing, and cleanup are outside the timer. Every variant
matches canonical bytes.

| Save variant | Total median | Serialize/write median |
|---|---:|---:|
| Whole JSON Vec | 890.56 ms | 553.03 ms |
| 8 KiB buffer | 934.98 ms | 172.69 ms |
| 64 KiB buffer | 861.03 ms | 140.77 ms |
| 1 MiB buffer | 872.80 ms | 137.97 ms |

The bounded 64 KiB buffer improves the isolated serialization/write stage and
has a small total-time improvement in this run. Disk synchronization remains
variable, and this new-path diagnostic does not reproduce all backup/history/
transport work of a user Save. The measurements justify the buffer choice,
while save responsiveness and all alpha latency gates remain open.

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

## Run it

```powershell
$env:PYTHONPATH = "python"
python tools/benchmark_alpha.py `
  --binary target/release/ezee.exe `
  --output artifacts/alpha-performance.json
```

In an extracted portable package, use `--binary ezee.exe`. The bundled raw
reference record, when present, is `evidence/alpha-performance.json` and its
CLI hash must match `BUILD_INFO.json`; file paths inside that record identify
the original measurement host, not files created during extraction. Run the
harness to generate a new local fixture and fresh measurements.

The default run uses three repetitions and builds 24 independent 64×64 quad
planes. This produces about 100k vertices and 100k triangles while staying
inside the public primitive limits. It records:

- the entire empty-service lifecycle: process launch, Client's initial
  inspection, a second inspection, and close/process teardown;
- dense scene construction, source/viewport summaries, and bounded snapshots;
- Bevel modifier creation and evaluated result on a small cube;
- saving the dense project;
- a 64×48 one-sample CPU render, including completion.

Each measurement contains raw samples, median, p95, minimum, and maximum. The
JSON also records the machine, release binary, fixture counts, generated project
files, render files, and binary SHA-256. Use a fresh output directory for comparisons so old
artifacts are not mistaken for a current run.

## Native application measurement — opt-in harness

`tools/benchmark_native.py` measures the production native editor through
ordinary egui updates. It launches a dedicated process with an isolated
settings file and runs a bounded scripted sequence: first UI/viewport update,
dense viewport cold and warm updates, deterministic camera orbit, numeric
object-transform preview, Apply, Save/reopen, and a 64×48 one-sample native
Render PNG. Each stage records raw samples, median, nearest-rank p95, minimum,
and maximum. The report also records the GPU adapter/backend, fixture digest,
saved projects, render digest, and preservation checks.

```powershell
python tools/benchmark_native.py `
  --binary target/release/ezee-app.exe `
  --output artifacts/native-performance-20261029.json `
  --repeats 3 `
  --side 320
```

The harness requires a fresh output stem and creates an isolated settings file
beside the report. It does not send pointer or keyboard events. Its
`ui_update_viewport_complete` timings include the ordinary UI update,
production viewport submission, and synchronous device wait, but exclude egui
GPU composition, window compositor/presentation latency, GPU timestamp queries,
and frame pacing. The launcher records process-to-exit time separately. The
first-update timer starts at main entry and excludes the OS loader before
main; neither measurement establishes startup-to-interactive latency or an
application FPS claim. `native_os_input_verified` and
`presentation_fps_verified` remain false in this evidence by design.

Startup is measured from main entry through the ordinary first update with the
editor's **default cube already present** (one object, 8 vertices, 6 faces).
The probe rejects project files, onboarding, recovery candidates, autosave, and
keymap overrides. It records `empty_scene_startup_budget_verified: false`; the
empty-scene budget remains open and must be measured separately.

The default terrain contains 103,041 vertices and 204,800 triangles. Its
deformed cells are explicitly triangulated so the fixture passes normal
transaction validation. Dense previews and Apply measure object transforms,
not the separate mesh-component transform benchmark. Saved projects and PNGs
remain beside the report for inspection. Startup and the cold viewport have
one sample per process; use separate fresh runs to inspect their variability.

The native stage report is a companion to the headless
`ezee_alpha_performance` record. Keep their timing boundaries separate and
retain stdout/stderr logs and the exact binary hash for comparisons. The v7b
integrated-binary result below is historical; the v10 measurements above
retain that completed package's identity. V11/V11b native measurements above
are bound separately to their own app hashes; unchanged headless CLI evidence
retains its explicit V10 vintage.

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

## Historical v9 integration — 2026-10-31

V9 keeps the v8 lazy component inventory, borrowed material matching, selection
pruning guard, and object-transform digest patch. It adds a safe single-command
TransformComponents validation fast path: the changed mesh is already validated
by the component kernel, so Scene validation skips only that one renderable-mesh
walk while retaining all scene-wide checks. Plain Transform, topology edits, and
multi-command batches retain full validation. Save now uses buffered
`serde_json::to_writer_pretty` into the existing atomic temp-file path; an
exact-byte test confirms canonical output.

Focused digest-contract, command-log, and component-transform tests passed.
The saved stage-instrumented investigation below records the historical
component-edit comparison; the v9b 580.1005 ms record is historical. The current
ordinary release component result is the v10 376.7154 ms comparison above.
Native v9 cold completion is 1,017.4742 ms
(one sample); medians are warm
35.9706 ms, orbit 35.0438 ms, preview 226.5616 ms, Apply 1,128.2191 ms,
Save stage 998.1142 ms, and small render 39.4547 ms. These scripted native
measurements do not establish OS-input delivery, presentation FPS, screen-reader
acceptance, or the 100 ms common-edit gate.

Cold completion is one sample; other reported values are three-sample medians.
The Save timing covers native Save through viewport-device completion. The
subsequent reopen/digest comparison is a correctness check outside that timer.

Raw v9 records are `artifacts/native-performance-v9-20261030.json` (native run
on 2026-10-31; filename retained),
`artifacts/alpha-performance-after-v9-20261030.json`, and
`artifacts/alpha-performance-comparison-v9-20261030.json`. The native app SHA-256
is `7d803b68db6f6556a7b4b946cc0cac275aedb974e32313922b519ab17dbaecf4`; the
headless CLI SHA-256 is `8d39674e778a757129903dd54ac71abc992db68f5966b8b7e6807d1aa9ef4230`.
Headless normalized contracts are equal at
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
The v9 headless dense-save median is 1,861.3939 ms, versus 1,106.5084 ms in v8;
buffered serialization therefore does not yet have evidence of a save speedup.
The subsequent matched investigation is recorded in the v9b evidence above.

The stage-instrumented diagnostic is
`artifacts/apply-perf-investigation-after.json`, compared with
`artifacts/apply-perf-investigation-before.json`: committed median 564.7321 ms
versus 830.2349 ms, with candidate validation reduced from 223.8963 ms to
2.7243 ms. These bench-internals stage timings are separate from the ordinary
v9b release run and preserve topology, selection, undo, digest, and save/reopen
correctness. They do not measure transport or human input latency.

## Historical v8 source evidence — 2026-10-30

V8 introduced lazy component inventory, borrowed material matching, guarded
selection pruning, and the object-transform digest patch. Raw reports are
`artifacts/native-performance-v8-20261030.json`,
`artifacts/alpha-performance-after-v8-20261030.json`, and
`artifacts/alpha-performance-comparison-v8-20261030.json`; historical extraction
is `artifacts/verify alpha responsive-v8c 20261030/verification.json`.
Native medians are warm 36.8992 ms, orbit 38.9691 ms, preview 226.5801 ms,
Apply 1,091.5953 ms, Save/reopen 1,040.4971 ms, and small render 36.5039 ms;
dense cold is 1,050.7374 ms. The v8 reports belong to different binaries than v9
and retain the same scripted-input limits. No public-alpha latency gate closed.

## Optimized release comparison — 2026-10-29

The same version-2 harness ran against a frozen original CLI and the optimized
release on the reference host. Its exact normalized source/viewport summaries,
bounded snapshot/wireframe, evaluated Bevel mesh, persisted content,
save/reopen digest, and render metadata/PNG contracts match. The comparison is
`artifacts/alpha-performance-comparison-20261029.json`; inputs are
`alpha-performance-before-v2-20261029.json` and
`alpha-performance-after-v2-20261029.json` under `artifacts/`.

The previous optimized development package bundled the same raw records as
`evidence/alpha-performance-before.json` and `evidence/alpha-performance.json`,
plus the harness and comparator under `tools/`. Fresh-extraction verification
at `artifacts/verify alpha optimized 20261029/verification.json` confirms the
packaged CLI SHA-256 is
`278ccf16c1368fd7fc9dc7aeb318e0c6292748492fb10d1d21f69efe95abee20`,
the bundled harness matches its measured hash, and both normalized contracts
equal `3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.
The archive is `ezee-3d-0.1.0-dev-alpha-optimized-20261029.zip` with SHA-256
`a9971b555770af0788762c424e9c213ab38358bd1f1144c6d9d789b18f385ee9`.
These identities bind the historical v2 evidence to that fixed build, rather
than to future source or release binaries. The historical v3b responsive package and
its evidence are recorded below.

| Public path | Before median | After median | Observed speedup |
|---|---:|---:|---:|
| Dense source summary | 2,606.83 ms | 918.51 ms | 2.84× |
| Dense viewport summary | 2,746.96 ms | 1,207.67 ms | 2.27× |
| Bounded source snapshot | 2,719.39 ms | 986.84 ms | 2.76× |
| Bevel add inside dense scene | 3,524.37 ms | 2,840.21 ms | 1.24× |
| Dense project save | 2,491.18 ms | 1,794.64 ms | 1.39× |

These three-sample wall-clock observations are descriptive; they do not prove
statistical significance or a latency gate. Construction has only one sample.
The empty-service lifecycle had a 148.40 ms outlier in the optimized run;
its 6.44 ms median does not establish native UI startup. See raw p95 and samples
instead of generalizing the median. The earlier exploratory measurements below
used a different harness run and must not be substituted as this comparison's
denominator, especially for variable disk/cache costs.

The implementation builds pass-local vertex and first-occurrence face lookup
tables, reuses face positions for normals, and borrows source meshes while
reusing their already validated statistics. Error order, geometry rules, and
API/file contracts stay unchanged. Exact evaluated targets retain independent
validation. See decision 0039 and the validation/snapshot regressions.

The dense reads are still near or above one second and mutations are still
multi-second. This is measured progress, not interactive-performance acceptance.

## Responsive source-state comparison — v3b — 2026-10-29

The historical v3b packaged CLI has SHA-256
`6d76ab12bd05026cc2544bce929e1e90522c398ccc02a32bfa1fe5a6d304a3e9`.
The previous package was `ezee-3d-0.1.0-dev-alpha-responsive-20261029`, with archive
SHA-256 `f2fcd172bbdb81aaca4834f2a902263579cd9bbda7938431d6b74a5f0ff873a7`.
Its fresh extraction report is
`artifacts/verify alpha responsive 20261029/verification.json`. The same
version-2 harness and normalized contract were used.
The raw record is `artifacts/alpha-performance-after-v3b-20261029.json` and
the comparison is `artifacts/alpha-performance-comparison-v3b-20261029.json`.
The before/after contract hash remains
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.

| Public path | v2 before median | v3b source median | Observed speedup vs before |
|---|---:|---:|---:|
| Dense scene build batch | 5,718.14 ms | 1,944.85 ms | 2.94× |
| Dense source summary | 2,606.83 ms | 924.72 ms | 2.82× |
| Dense viewport summary | 2,746.96 ms | 1,156.11 ms | 2.38× |
| Bounded source snapshot | 2,719.39 ms | 921.83 ms | 2.95× |
| Bevel add inside dense scene | 3,524.37 ms | 2,121.01 ms | 1.66× |
| Dense project save | 2,491.18 ms | 2,409.80 ms | 1.03× |
| Small-cube render startup/completion | 42.14 ms | 36.55 ms | 1.15× |

The dense-save before value in the v3b comparison is 2,491.18 ms; the table's
v3b packaged median is 2,409.80 ms. Three-sample wall-clock values remain
descriptive and do not establish a latency gate. Equal contracts show behavior
preservation for this fixture only; they do not close the native responsiveness
or 100 ms edit gates.

## Previous packaged responsive source-state comparison — v4 — 2026-10-29

The previous packaged source CLI has SHA-256
`02e22e7bdbe8b8607ea46e95b5d8eea20d5354010767a185f1128cdeb24351b3`; the
native app has SHA-256
`cd18f3c0b33fe31313910fac8a646d7ed1e7ce523aa691c50d21e4cd3326fd4b`.
The previous package is `ezee-3d-0.1.0-dev-alpha-responsive-v4-20261029`, with archive
SHA-256 `733acd9f5480b6cb2cc3f8d3182e8d9bba4c290bf912aaa3f4fbdded86c00302`.
This v4 record remains the prior responsive baseline.
Its fresh extraction report is
`artifacts/verify alpha responsive-v4 20261029/verification.json`. The raw record is
`artifacts/alpha-performance-after-v4-20261029.json` and the comparison is
`artifacts/alpha-performance-comparison-v4-20261029.json`.
The comparison reports `contract_equal: true`; the normalized contract hash is
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.

| Public path | v2 before median | v4 source median | Observed speedup vs before |
|---|---:|---:|---:|
| Dense source summary | 2,606.83 ms | 900.44 ms | 2.90× |
| Dense viewport summary | 2,746.96 ms | 1,127.27 ms | 2.44× |
| Bounded source snapshot | 2,719.39 ms | 907.01 ms | 3.00× |
| Bevel add inside dense scene | 3,524.37 ms | 1,917.69 ms | 1.84× |
| Dense project save | 2,491.18 ms | 1,571.33 ms | 1.59× |
| Small-cube render startup/completion | 42.14 ms | 28.44 ms | 1.48× |

These three-sample wall-clock values remain descriptive and do not establish a
latency gate. Equal contracts show behavior preservation for this fixture only;
they do not close the native responsiveness or 100 ms edit gates.

### Transaction stage diagnostic — v4

The latest stage record is `artifacts/single-dense-mesh-stage-breakdown-20261029.json`.
For the sparse-ID 103,041-vertex mesh, committed `Scene::execute` transform
median is **2,509.4672 ms**. Stage medians are: candidate clone **21.6617 ms**,
apply **437.3723 ms**, validate **866.0226 ms**, pre-content digest **480.9304
ms**, pre-state digest **24.1610 ms**, post-content digest **498.9833 ms**,
post-state digest **23.8854 ms**, history swap **16.7905 ms**, journal append
**0.0015 ms**, transaction ID **0.0088 ms**, and response **0.0109 ms**. The
first-sample journal base capture is **24.1248 ms** and later samples are zero
because the session base is already captured. The measured stages explain the
multi-second transaction path but do not make the 100 ms common-edit target.

## Previous packaged responsive source-state comparison — v5/v5b — 2026-10-29

The prior v5/v5b packaged release uses CLI SHA-256
`e6e0684d49a610f6b1a0f9e10180c7477ef9c3b508b1a86d0e74904765b1e521` and native
app SHA-256 `f37f1e522395ba1b860f05a314746cf9b23a2d92e6fa03c66799260b2b7e9487`.
The package is `ezee-3d-0.1.0-dev-alpha-responsive-v5b-20261029`, archive
SHA-256 `7395fc2428be4015335864e1179956201407c90ac72c07edbe9fb2edeb95474b`,
and fresh extraction is verified at
`artifacts/verify alpha responsive-v5b 20261029/verification.json`. The raw record is
`artifacts/alpha-performance-after-v5-20261029.json`; the comparison is
`artifacts/alpha-performance-comparison-v5-20261029.json`. The before binary
is the v4 CLI and the after binary is the packaged v5 CLI. The normalized
contract hash remains
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`, and the
comparison reports `contract_equal: true`.

| Public path | v4 median | v5 source median | Observed speedup vs v4 |
|---|---:|---:|---:|
| Dense source summary | 900.44 ms | 175.325 ms | 5.14× |
| Dense viewport summary | 1,127.27 ms | 393.069 ms | 2.87× |
| Bounded source snapshot | 907.01 ms | 407.955 ms | 2.22× |
| Bevel add inside dense scene | 1,917.69 ms | 1,049.180 ms | 1.83× |
| Dense project save | 1,571.33 ms | 956.639 ms | 1.64× |
| Small-cube render startup/completion | 28.44 ms | 26.645 ms | 1.07× |

The v5 fixture remains 24 independent 64×64 planes with 101,400 vertices and
196,608 triangles before the modifier cube. These three-sample wall-clock
observations are descriptive; the one construction sample is not a
statistical distribution. Equal contracts establish behavior preservation for
this fixture only. They do not establish native UI startup, FPS, pointer
latency, or responsiveness, and the 100 ms edit gate remains open. The
packaged verification records `public_alpha_gates_complete: false`; this remains
a development build rather than a supported public alpha.

### Digest-cache transaction diagnostic — v5

`artifacts/single-dense-mesh-digest-cache-opt-20261029.json` is the companion
release benchmark for one sparse-ID, reversed-order mesh with 103,041 vertices,
102,400 faces, and 204,800 triangles. It preserves exact undo and save/reopen
mesh, selection, and digest correctness. The committed transform median is
**1,227.4754 ms** (reported as 1,227.48 ms in roadmap gates), about 2.04× lower
than the v4 stage record's 2,509.4672 ms, but still above the 100 ms target.

| Stage or operation | Median |
|---|---:|
| Mesh validation | 215.2114 ms |
| Object transform including validation | 368.3001 ms |
| Candidate clone | 8.2510 ms |
| Candidate apply | 363.0392 ms |
| Candidate validation | 194.9740 ms |
| Pre-content digest | 0.0022 ms |
| Pre-state digest | 22.7429 ms |
| Post-content digest | 456.5035 ms |
| Post-state digest | 24.1918 ms |
| History swap | 5.6348 ms |
| Journal append | 0.0014 ms |
| Transaction ID | 0.0056 ms |
| Execution response | 0.0072 ms |
| Undo | 515.8994 ms |

The pre-content digest cache removes the repeated pre-state content walk, while
the post-content digest remains a dominant stage. The stage probe times the
transaction core only; Python/RPC transport and native UI/input are excluded.
As with the v4 diagnostic, this is optimization evidence rather than a passing
interaction budget.

## Historical packaged responsive comparison — v6d (v6 source-equivalent) — 2026-10-29

The prior package is `ezee-3d-0.1.0-dev-alpha-responsive-v6-20261029`
(archive SHA-256 `c974655e39860b33fb73ceb3d0016f454cc7db00486d867b51154d93ebc97248`).
V6d retains the same binaries and v6 measurements.

Historical packages remain available as
`ezee-3d-0.1.0-dev-alpha-responsive-v6b-20261029` and
`ezee-3d-0.1.0-dev-alpha-responsive-v6c-20261029`. V6d includes the latest
`tools/verify_native_os_input.py` helper; input dispatch remains separate from
observed workflow acceptance, so the native-input gate stays open.

The historical v6d package is `ezee-3d-0.1.0-dev-alpha-responsive-v6d-20261029`,
29,605,412 bytes, archive SHA-256
`f30b74bf98865c4cb84ae2367350c162a92ea92e6cc264973520c9140a8ff530`.
Packaged CLI SHA-256 is
`1b3cab1d7073eddeac8762f206399be7286f9a35e2cae5efbfcc77ea3162a62a` and native
app SHA-256 is `84ad4e1b06affeb251753cc0667cb920dd4eb2d0d771a0d8e516bc67a8dfd987`.
Fresh extraction is verified at
`artifacts/verify alpha responsive-v6d 20261029/verification.json`. The raw run is
`artifacts/alpha-performance-after-v6-20261029.json`; its comparator is
`artifacts/alpha-performance-comparison-v6-20261029.json`. The before binary is v5 and the after binary is the v6 source-equivalent binary
packaged as v6d; the same version-2 harness, host, and fixture
report `contract_equal: true` with normalized contract hash
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`.

V6d also bundles the original v2 baseline record at
`artifacts/alpha-performance-before-v2-20261029.json`; its baseline binary SHA-256
is `df8f28b1631bfd229febf6d1e94f898a61cfc76d1c1ab40f0841024fdf077acb`.
The v6 source comparison above remains incremental from the v5 binary
`e6e0684d49a610f6b1a0f9e10180c7477ef9c3b508b1a86d0e74904765b1e521`.
Both records use the matching version-2 harness and normalized contracts.

| Public path | Prior v5 median | V6 median |
|---|---:|---:|
| Dense source summary | 175.325 ms | 180.444 ms |
| Dense viewport summary | 393.069 ms | 413.073 ms |
| Bounded source snapshot | 407.955 ms | 201.466 ms |
| Bevel add inside dense scene | 1,049.180 ms | 1,114.472 ms |
| Dense project save | 956.639 ms | 728.174 ms |
| Small-cube render startup/completion | 26.645 ms | 36.875 ms |

Bounded snapshots and saves improved in this run; source/viewport summaries,
Bevel add, and the small render have higher medians. Three samples do not
establish statistical significance or a passing latency budget. The source
fixture still contains 101,400 vertices and 196,608 triangles across 24 planes.
V6 verification reports `public_alpha_gates_complete: false`; the 100 ms common
edit, native UI/FPS, OS-input, screen-reader, expert-review, and support/publication
gates remain open.

### Component-transform stage diagnostic — v6

`artifacts/single-dense-mesh-transform-opt-20261029.json` measures the same
sparse-ID, reversed-order mesh with 103,041 vertices, 102,400 faces, and 204,800
triangles. Committed transform median is **1,082.5630 ms** (1,082.56 ms in the
roadmap), compared with 1,227.4754 ms in v5. Exact topology, unselected positions,
selection, undo, digest, and save/reopen checks pass.

| Stage or operation | V6 median |
|---|---:|
| Candidate clone | 8.4145 ms |
| Candidate apply | 220.2215 ms |
| Candidate validation | 198.4085 ms |
| Pre-content digest | 0.0019 ms |
| Pre-state digest | 22.9949 ms |
| Post-content digest | 456.6517 ms |
| Post-state digest | 23.7472 ms |
| Undo | 512.1103 ms |

The component-transform fast path reduces candidate apply; post-content digest
remains the largest measured stage. This benchmark excludes Python/RPC and
native UI/input. It does not establish preview latency, other edits, or the
100 ms common-edit gate. The same v6 source validation passed 521 workspace
tests (13 ignored), 154 native-app tests (10 ignored), formatting, strict Clippy,
and release build. Python ran 186 cases: 185 passed and one opt-in native case
skipped. The new `properties_and_viewport_action_controls_publish_names_and_focus`
regression expands synthetic accessibility coverage; native acceptance remains open.

## Single 100k-vertex mesh measurement — 2026-10-29

The ignored release benchmark `crates/ezee-core/tests/dense_mesh_benchmark.rs`
measures one sparse-ID, reversed-order quad grid with **103,041 vertices,
102,400 faces, and 204,800 triangles**. It exercises validation, source
summary, object component transform, committed `Scene::execute` transform,
undo, and exact save/reopen restoration. Raw evidence is
`artifacts/single-dense-mesh-20261029.json`.

| Path | Median | p95 | Scope |
|---|---:|---:|---|
| Mesh `validate_renderable` | 224.49 ms | 236.54 ms | One mesh, validation only |
| Object component transform including validation | 448.61 ms | 449.85 ms | Clone/setup outside timer |
| Source compact summary | 711.17 ms | 763.58 ms | One mesh, exact summary/digest path |
| Committed `Scene::execute` transform | 3,294.21 ms | 3,311.14 ms | Transaction/history/journal/validation/digests |
| Undo | 1,131.38 ms | 1,322.09 ms | Exact mesh/selection/digest restoration |

The common-edit budget is **100 ms**; all three committed samples exceeded it,
so this roadmap gate remains open. The object-only and committed timings make
the transaction/history/digest path the next optimization target. The benchmark
does not measure native preview latency, pointer delivery, or other edit types.

### Transaction follow-up — v3b source state

The same 103,041-vertex sparse-ID fixture was rerun after the transaction
changes. The primary record is
`artifacts/single-dense-mesh-transaction-opt-20261029.json`: committed
`Scene::execute` transform median **2,390.2288 ms** (2,344.1485–2,496.9596 ms),
with undo median 1,131.38 ms. A second noisy repeat is
`artifacts/single-dense-mesh-transaction-opt2-20261029.json`: committed median
**2,571.4256 ms** (2,568.3956–2,632.4489 ms), with undo median 1,077.28 ms.
Both records preserve topology, selection, undo, digest, and save/reopen
correctness, but both remain far above the 100 ms target. Treat these as source
state evidence for the responsive candidate, not as packaged-release evidence.

## Earlier exploratory baseline — 2026-10-29

The default run completed on Windows build 19045, Intel64 Family 6 Model 85
Stepping 7. The release CLI identity is recorded by SHA-256 in
`artifacts/alpha-performance-20261029.json`. The fixture contains 24 separate
planes: **101,400 vertices, 98,304 quads, and 196,608 triangles** before the
separate modifier cube is added. It reaches the aggregate scene scale targets;
it does not establish a single 100k-vertex mesh editing result.

| Public path | Median | p95 | Scope |
|---|---:|---:|---|
| Empty service lifecycle with two inspections | 6.38 ms | 6.90 ms | Includes process teardown; not UI startup |
| Dense source summary | 2,715.68 ms | 2,794.26 ms | Full dense scene; small output |
| Dense viewport summary | 2,733.47 ms | 2,748.64 ms | Full evaluated scene; small output |
| Bounded source wireframe snapshot | 2,830.76 ms | 2,904.47 ms | Output cap does not cap evaluation work |
| Add two-segment Bevel to small cube | 3,968.33 ms | 4,018.69 ms | Tiny edit inside the dense scene; includes transaction validation/history |
| Evaluate the Bevel cube | 1.03 ms | 1.21 ms | Cube-only evaluated result |
| Save dense project | 6,096.27 ms | 6,704.47 ms | Dense planes plus cube; about 71 MB of JSON |
| 64×48 one-sample cube render | 119.63 ms | 132.76 ms | Full synchronous render and PNG completion |

Construction took **6,077.31 ms in one observation**. It is intentionally not a
multi-sample construction distribution. Other rows have three raw samples;
p95 uses nearest rank, so with three samples it equals the maximum. First/cold
OS-cache behavior and sustained-load variability are not established by this run.

These results expose alpha bottlenecks. Exact summaries and capped snapshots
still cost about 2.7–2.9 seconds at this aggregate scale. Adding a tiny Bevel
command inside that scene costs about 4 seconds, while querying that cube's
evaluated result costs about 1 ms. This suggests scene-wide transaction and
validation work deserves profiling before promising interactive dense edits.
Saving takes seconds and does not prove the native UI remains responsive or
shows progress. These are measured gaps, not passing alpha performance gates.

## Interpretation

The dense fixture is deliberately mechanical: repeated planes stress JSON
transport, mesh validation, summary evaluation, serialization, and bounded
agent snapshots. It is useful for regression detection and scale coverage, but
does not represent a production asset's topology, materials, or modifier mix.
The benchmark does not assert a latency threshold and does not mark the alpha
performance gate complete.

Headless timings include Python/JSON transport and, for save/render, filesystem
work. They do not measure native UI startup, viewport frame rate, GPU timestamps,
pointer latency, device-loss recovery, or interaction responsiveness. The
native GPU benchmark remains the authoritative path for render submission and
cache counters:

```powershell
$env:EZEE_VIEWPORT_BENCH_SAMPLES = "7"
$env:EZEE_VIEWPORT_BENCH_SIDES = "32,64,224"
$env:EZEE_VIEWPORT_BENCH_OUTPUT = "artifacts/viewport-benchmark.json"
cargo test -p ezee-app viewport_benchmark_dense_terrain --release -- --ignored --nocapture
```

That ignored test needs a working GPU and remains separate from this SDK
harness. Its result should be inspected for cold/completed frame time, shadow
build time, cache uploads, and world updates before making a 60 FPS or 100k
triangle support statement.

## Native viewport benchmark — 2026-10-29

The release `viewport_benchmark_dense_terrain` completed on Windows with an
NVIDIA GeForce RTX 3090 Ti using Vulkan. The exact JSON record is
`artifacts/viewport-benchmark-20261029.json`. It renders a deformed quad
terrain at 1280×720 with three lights and seven camera-only warm samples per
case. The reported completion time includes synchronous device completion;
CPU submission excludes the UI and texture readback.

| Grid side | Vertices | Triangles | Cold completion | Warm completion median (range) | CPU submit median | Shadow BVH build |
|---:|---:|---:|---:|---:|---:|---:|
| 32 | 1,089 | 2,048 | 10.1363 ms | 0.5393 ms (0.4459–0.7012) | 0.1968 ms | 0.3823 ms |
| 64 | 4,225 | 8,192 | 57.4000 ms | 1.0903 ms (0.8369–1.5465) | 0.6397 ms | 1.8543 ms |
| 224 | 50,625 | 100,352 | 4,934.6261 ms | 21.7530 ms (20.1561–22.6026) | 8.0495 ms | 30.3231 ms |

The largest case recorded one local mesh build, one draw upload, and one world
update for the camera-only warm samples. These are useful production-pipeline
measurements and confirm the 100k-triangle fixture path on this reference GPU,
but they are not an application FPS claim: the benchmark excludes UI work,
input delivery, texture readback, and GPU timestamp queries. Native viewport
responsiveness and the public performance gate therefore remain open.

## Native viewport benchmark — v4 — 2026-10-29

The historical v4 GPU record is `artifacts/viewport-benchmark-v4-20261029.json`:
Windows, NVIDIA GeForce RTX 3090 Ti, Vulkan, 1280×720, three lights, and seven
camera-only warm samples per case. Completion includes synchronous device
completion and excludes UI, input, texture readback, and GPU timestamp queries.

| Grid side | Vertices | Triangles | Cold completion | Warm completion median (range) |
|---:|---:|---:|---:|---:|
| 32 | 1,089 | 2,048 | 11.3805 ms | 0.4807 ms (0.4253–0.6479) |
| 64 | 4,225 | 8,192 | 56.5811 ms | 0.8617 ms (0.8282–1.0930) |
| 224 | 50,625 | 100,352 | 4,829.5473 ms | 21.2761 ms (20.6192–22.9917) |

The largest case used three local builds, three draw uploads, and three world
updates across the three fixture loads; camera-only warm redraws reuse those
resources. This is a production-pipeline measurement on one reference GPU,
not an application FPS claim. Native UI responsiveness and the public
performance gate remain open.

## Next profiling and optimization sequence

These candidates come from reading the source, not sampled CPU profiles.
The wall-clock results do not establish which candidate dominates. Start with
scoped timers or a sampling profiler, then optimize in this order:

1. **Mesh validation and summary duplication — initial pass delivered.** The
   temporary vertex/face indexes and source-only statistics reuse remove the
   measured repeated scans and duplicate source validation. Continue profiling
   topology/half-edge work and all remaining callers before adding persistent
   caches or claiming linear complexity for the complete validator.
2. **Whole-scene mutation work — v5 pass delivered.** The digest-cache
   optimization removes the repeated pre-content digest walk while preserving
   atomic rollback, deterministic journal replay, allocator watermarks, and
   undo/save-reopen guarantees. Candidate apply, validation, and post-content
   digest remain the next measured costs; continue profiling before changing
   ownership or invalidation rules.
3. **Digest and evaluation-cache overhead.** The v5 pre-content digest median is
   0.0022 ms, but post-content digest remains 456.5035 ms on the single-mesh
   fixture. Evaluate incremental content digests or shared immutable geometry
   only with complete invalidation and contract tests; do not infer a complete
   linear-complexity claim from this fixture.
4. **Save and transport breakdown.** Time validation, pretty-JSON encoding,
   temporary-file write, `sync_all`, backup copy, and the `project.save`
   response digest independently. Also separate request/response transport
   from scene work. A 71 MB project makes disk and encoding costs meaningful.

Rerun the same release harness after each change and check output/digest
equality. Extend coverage with a single 100k-vertex mesh edit and existing-file
save before making interaction or save-progress claims. No source review alone
closes the performance gate.

## Current release-gate boundary

This harness closes the missing *measurement mechanism* and supplies a dense
scale baseline. It leaves these decisions open until a reference machine and
representative human workflow are selected:

- the roadmap's 100k-triangle viewport interaction target;
- the single 100k-vertex mesh edit target and UI responsiveness;
- interactive startup and large-project save progress (subsequent [ordinary scene inspection](../benchmarks/README.md#full-scene-inspection) and [zero-row render metadata](acceptance/RENDER_AND_VIEWPORT_20261209.md) checks cover those two separate gates);
- native GPU device-loss recovery and environment/reflection parity.

Keep the raw JSON with the package verification record. Compare medians and p95
within the same binary, machine, fixture, and renderer configuration.
The verified V14 package is `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v14-verified-20261031.zip`; extraction evidence is `artifacts/verify alpha responsive-v14-verified 20261031/verification.json`. Native input, presentation FPS, and interactive responsiveness remain unverified.
