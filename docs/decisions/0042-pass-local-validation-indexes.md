# 0042 — Keep mesh validation indexes pass-local and client cleanup owned

Date: 2026-10-31

## Decision

Build mesh-validation lookup structures for the duration of each immutable
validation pass. Use `HashMap`s for vertex positions and directed half-edges,
`HashSet`s for component and per-face corner membership, a max-component-ID
observation for allocator safety, compact incident counts, and one shared
half-edge visited array for vertex-fan traversal. Do not persist these indexes
on `Mesh` or introduce a schema/cache invalidation contract. Validation remains
responsible for the same source-order diagnostics: malformed UV and face
records keep their existing precedence, the lowest invalid vertex remains the
reported fan diagnostic, and directed-edge errors retain their text and source
orientation.

Give every loopback client an RAII registration guard that owns its event sender,
stop flag, and writer thread. Dropping the guard must unregister the sender and
join the writer on malformed input, disconnect, and socket-write failure. This
makes cleanup independent of which fallible read/write path exits the client;
normal replies, render-event delivery, authentication, client limits, and the
loopback-only token contract remain unchanged.

## Evidence

Two new cases in the eight-test `validation_index` suite cover sparse/reversed
disconnected vertex fans and duplicate directed edges, repeatedly checking
deterministic diagnostics, and near-`u64::MAX` component IDs without dense
allocation. The latter confirms the allocator boundary at
`next_component_id == max_id + 1` and rejection when it would reuse an ID.

Focused app coverage includes the malformed authenticated-packet cleanup test
and the two-client draft/dialog conflict and replay test. The workflow verifies
read and dry-run access while drafts/dialogs are pending, rejects stale revision
writes without changing content or journal state, rediscovers the current
revision, commits once, exercises undo/redo, and confirms command-log replay
matches the committed digest. Focused native accessibility coverage names
outliner visibility, shape controls, and material-dropdown focus outlines.

Final workspace validation passes **586 Rust tests / 0 failed / 13 ignored**,
including **195 native-app tests / 10 ignored**. The workspace log is
`artifacts/rust-v13-final-workspace-20261031.log` (SHA-256
`f5689d4739ba5cccddd1f75de7409c6af74c3790f66afa7824463ae07f54c4b3`); strict
Clippy passes with log SHA-256
`c97aa59bc37fdd14634d11c1a138d950a5048cb4fa188f054e2123d0cb0b9170`.
Exact-release Python validation records **228 cases: 227 passed / 1 opt-in
native skipped** (log SHA-256
`afd8f75a9c7bcacb0aa3fa9f1633337bbd228fcd48616ef688d8435f93b35e6e`).

The release-bound dense comparison records command **343.1921 ms → 338.5902 ms**
(a **1.3409% descriptive reduction**) and undo **534.8 ms → 531.2498 ms** on
the 103,041-vertex / 204,800-triangle fixture, with all recorded preservation
checks passing. Reports are `artifacts/dense-validation-index-before-v13-20261031.json`
(SHA-256 `0e2c69db41ab05a3c8d50ccbc419f42329efe2cea17ba8c84e53f14cdb3e840b`) and
`artifacts/dense-validation-index-after-v13-20261031.json` (SHA-256
`852248f76b3636124ea2a179d76d740381585a151d9ca2366c9f7d44424cd8fd`), using
candidate executable SHA-256
`b2bfe472ca2f500dacf45a24dcdcf5295c072cb0c179835f9f5cb02e8fb4da9e`.
The isolated validation stage varies **214.9738 ms → 218.6811 ms**, a small
descriptive increase; no isolated validation speedup is claimed. The 100 ms
edit gate remains open.

The V12-to-V13 headless comparison has compatible configuration and equal
normalized contracts. Comparison SHA-256 is
`9f99c8a15a682a21fd4998d3938cf18b0c3f31f42ee5365ecf0c7269568c3b0a`; V13
report SHA-256 is
`1987ff43e808563c292b19192a99e096e7d07c505c688c130b2ec94042e4d6d3`, with
release CLI SHA-256
`71dcf5103e595ced3a2e58ed8e6b3d4ec97093de0f20e4622754c6477240da20` and
harness `62fe3575999470f4cd6d89332d86eb0027d932e818967d2f442b69c7632f80d5`.
V13 medians are lifecycle **6.5291 ms**, dense build **1020.5972 ms**, source
summary **99.7441 ms**, viewport **235.9000 ms**, bounded snapshot **121.8975 ms**,
Bevel add **1023.7125 ms**, evaluation **0.8516 ms**, Save **828.4144 ms**, and
small render **31.1681 ms**. Headline source/viewport/snapshot reductions are
roughly 43–49% versus V12 and descriptive only; all acceptance flags remain
false.

Native-v2 reports bind app SHA-256
`96b2d0913938cb5594826b18c4b12c484c301b0ff8bd643808543e7c276872f6`.
Empty startup is **705.7920 ms** from
`artifacts/native-performance-v13-empty-20261031.json` (SHA-256
`da688b2d7a3977b426fd86da6bc3a9b86a746832784fed69a5b366cfaba6881`); default
startup is **851.0122 ms** from
`artifacts/native-performance-v13-default-20261031.json` (SHA-256
`09c411a07b88265ac2a7bea0a2bb176dd2c97f01c7e884eb8dfed978275626d1`). Default
stages are cold **1023.9111 ms**, warm **36.0632 ms**, orbit **34.0861 ms**,
preview **246.7829 ms**, Apply **807.3992 ms**, Save **1102.8627 ms**, and
render **28.4010 ms**; all five preservation checks pass. These are scripted
measurements only.

## Compatibility and limits

Native schema 21 and readable schemas 1–21 are unchanged. Public commands,
JSON-RPC/Python/MCP contracts, command-log format, history semantics, and
allocator behavior remain compatible. The maps are ephemeral and are not a
persistent mesh cache; the measurements above are descriptive and do not
establish a general speedup, memory reduction, or passing latency budget. The pre-change native capture
retry sent zero keyboard/pointer packets and is not V13 acceptance evidence.
Native OS input, NVDA/Narrator and expert review, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit target, save
responsiveness, support/publication policy, Boolean coverage, and sustained
fuzzing remain open.

Final V13 package verification passed for `artifacts/ezee-3d-0.1.0-dev-alpha-responsive-v13-verified-20261031.zip`. Fresh extraction authority is
`artifacts/verify alpha responsive-v13-verified 20261031/verification.json`. The earlier v13-final archive is preserved as an intermediate historical package.
The verification matched the packaged CLI/app binary hashes, schema 21, registry
(92 commands, 51 native actions, 143 entries), packaged Python workflow, sample
assets, launchers, and human-guide documentation. Public-alpha acceptance is
still false: native OS input, NVDA/Narrator and expert review, presentation FPS,
interactive/cache-qualified startup, the 100 ms committed-edit target, save
responsiveness, support/publication policy, Boolean coverage, and sustained
fuzzing remain open.
