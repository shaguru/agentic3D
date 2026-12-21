# 0039 — Indexed validation and source snapshot reuse

Date: 2026-10-29

## Decision

Build temporary stable-ID lookup tables during mesh validation. Resolve each
face's vertex positions once and compute its polygon normal from those same
positions using the existing translated double-precision sum. Use a
first-occurrence face index for UV and corner-normal records. Skip that index
when neither attribute is present.

Preserve validation order, error messages, thresholds, finite-coordinate checks,
component allocation rules, topology/planarity/convexity rejection, and the
public `Mesh::vertex`, `Mesh::face`, `positions`, and `normal` query behavior.
Duplicate face IDs must still use the first face for the earlier UV check;
the lookup table must not silently replace it with a later duplicate.

For source scene summaries and wireframes, borrow the exact persisted mesh and
reuse its validated statistics. Viewport and render targets still sample their
own branches and validate the resulting geometry. Exact bounds/counts include
matching objects omitted by output caps.

## Rationale

The original validator scanned the entire vertex array per face corner and
resolved face positions again for the normal. UV/corner-normal validation
also scanned all faces per attribute record. These repeated searches grew
quadratically for dense grids. Local BTreeMap indices avoid those searches
without a persistent cache, invalidation policy, new dependency, or data-model
change. Source inspection also performed the same validation twice around a
full clone even though no evaluation was requested.

The changes reduce redundant work; they do not bypass safety checks or prove
all latency targets. Whole-scene validation, transaction/history clones,
digests, cache-key serialization, topology work, and disk writes still need
measurement.

## Evidence contract

`tools/benchmark_alpha.py` version 2 records exact CLI/harness hashes, machine
configuration, normalized source/viewport summaries, bounded snapshot and
evaluated-cube hashes, persisted content, save/reopen equality, and render
metadata/PNG hashes. Contract extraction is outside the existing timers.
`tools/compare_alpha_performance.py` rejects incompatible configurations and
checks output parity before reporting descriptive timing ratios.

`tests/validation_index.rs` covers sparse/reordered IDs, malformed references,
duplicate records, attribute/error precedence, geometry limits, and precise
normals. A private test retains the bevel construction mode's collinear rules.
`tests/snapshot_perf_contract.rs` covers evaluated divergence, caps, invalid
omitted objects, shape animation, and unchanged scene/journal state.

The ignored release-only `tests/dense_mesh_benchmark.rs` separately measures a
single 103,041-vertex mesh through validation, summary, object component edit,
committed command, and undo, verifying save/reopen and exact content restoration.
That fixture is distinct from the SDK's 24-object scale baseline. A passing
correctness run is not a passing 100 ms edit or native UI performance gate.

## Compatibility

Native schema 21, registry versions/counts, journals, command names, and all
wire/Python/native action contracts remain unchanged. Performance artifacts
carry their own benchmark and contract versions.
