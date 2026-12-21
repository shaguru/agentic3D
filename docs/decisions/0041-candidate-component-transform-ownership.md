# 0041 — Let the scene candidate own component-transform rollback

Date: 2026-10-31

## Decision

Scene transactions already clone a disposable candidate before applying commands.
Use a crate-private `Object::transform_components_in_place` on that candidate,
avoiding a second rollback clone of the object's mesh and shape-key payload.
Keep the public `Object::transform_components` wrapper atomic: it retains its
rollback copies and restores them if the operation fails. Preview candidates
and failed command batches remain disposable through the existing scene path.

Build the scene validator's source-vertex membership index only when at least
one shape key contains authored vertices. Objects with no authored targets need
no index; when targets exist, the same membership and duplicate-target checks
still run. Mesh, shape-key, finite-coordinate, modifier, and scene validation
remain in place. The transaction candidate, history, journal, and digest work
still have their existing ownership and commit boundaries.

## Evidence

The focused component-transform and digest-contract suites pass **5 and 11
tests**. The added digest regression checks direct public-object rollback and
scene rollback after geometry validation fails, including earlier commands in
a rejected batch. Existing reference-digest, shared-cache, shape-key,
undo/redo, journal, and save/reopen coverage remains applicable.

`artifacts/cache-transfer-comparison-candidate-ownership-20261031.json` binds
the raw reports and executable identities. The ordinary-release baseline
executable is
`e2a1db01f8185d326291f48f973ade83b9edb014e821212bad3cf8c98ad66020`;
the candidate executable is
`1203facfecd709f3123980c3dbc0280371da2f88dc54a147a28cc23d2233f285`.
The sparse/reversed fixture contains one 103,041-vertex / 204,800-triangle mesh
and translates one selected interior vertex. Three samples per executable
record committed-transform medians of **401.5758 ms → 343.2042 ms** and undo
medians of **570.2354 ms → 529.9026 ms**. The descriptive transform reduction
is **14.54%**; these wall-clock samples do not establish statistical
significance or a portable latency guarantee.

Both reports preserve exact topology, unselected positions, selection, undo,
and save/reopen mesh/selection/digest parity. The reports are
`artifacts/dense-candidate-ownership-before-20261031.json` and
`artifacts/dense-candidate-ownership-after-20261031.json`. Stage instrumentation
is disabled; zero-valued stage fields are not measurements. Public-object
timing, headless RPC, native preview, input, presentation FPS, and other edit
types retain separate scopes. The **100 ms common-edit gate remains open**.

## Compatibility

Native schema 21, readable schemas 1–21, public command/results, canonical
digest bytes, Python/MCP contracts, and allocator/history semantics remain
unchanged. No dependency or persistent cache is introduced. Final V12 source
validation passes 581 Rust tests / 13 ignored; the exact-release Python suite
records 227 passed / 1 opt-in native skipped.
[Progress](../PROGRESS.md#v12-source-integration--2026-10-31) records exact
release hashes, headless/native measurements, and the external fresh-package
authority. Package extraction success and broader acceptance are not inferred
from focused tests or the benchmark comparison.
