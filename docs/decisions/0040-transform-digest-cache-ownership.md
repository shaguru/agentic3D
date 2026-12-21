# 0040 — Transfer disposable canonical digest caches

Date: 2026-10-31

## Decision

For the existing single-command object/component transform digest fast path,
transfer the old scene's canonical JSON cache into the validated transaction
candidate after capturing the pre-commit digest and state. Use
`Arc::unwrap_or_clone` before patching the tree: uniquely owned caches can be
reused, while other cloned scenes retain an isolated copy.

The typed scene, history, and journal remain the source of truth. Losing a
disposable cache on a fallback or later error is safe because it can be rebuilt
from the unchanged typed scene. The candidate still uses the full canonical
digest path when the fast path's command, settings, cleanup, or shape guards do
not match. Commit ordering, mesh validation, JSON formatting, and BLAKE3 digest
semantics remain unchanged.

## Evidence

`crates/ezee-core/tests/digest_contract.rs` compares against the independently
rebuilt canonical reference and covers shared warm-cache branches, repeated
edits, undo/redo, and journal replay. Existing tests retain cleanup fallbacks,
shape keys, corner normals, finite transform values, and save/reopen parity.
The focused digest, command-log, and component-transform suites pass 22 tests.

`artifacts/cache-transfer-comparison-20261031.json` identifies ordinary release
executables and raw three-sample reports for the sparse/reversed single-mesh
fixture: 103,041 vertices, 102,400 faces, and 204,800 triangles. The preserved
v9b executable rerun measured a 560.3352 ms committed transform median; the
cache-transfer executable measured 376.7154 ms. The after run preceded the
baseline rerun in the same isolated session. This descriptive 32.77% reduction
is not a statistical or portable latency guarantee.

Both runs preserve exact topology, unselected positions, selection, undo mesh
and digest, and save/reopen mesh/selection/digest. Native interaction, other
edit types, RPC, and cold-cache behavior are separate measurements. The 100 ms
common-edit gate remains open.

## Compatibility

Native schema 21, registry versions, command results, public digests, Python,
MCP, and wire contracts are unchanged. No persistent cache or new dependency is
introduced. Complete release validation and package acceptance are recorded by
the milestone integration evidence rather than inferred from these focused
checks.
