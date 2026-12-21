# 0047: Represented Boolean output audit and disposable mesh candidates

Date: 2026-11-04. Status: **bounded implementation decision; full G3 remains
open pending numerical certification and broader acceptance**.

## Context

The f64 result prototype classifies fragments and checks closed topology and
shell winding. Those checks do not establish that a surface is embedded or that
its features survive storage in the application's f32 editable mesh. A graph
can be closed and still contain intersecting shells. Distinct f64 events can
also round to one binary32 coordinate at a large world translation.

The application needs a real conversion path before scene/modifier integration.
It must preserve the existing source, event, and fragment contracts and keep
unproved construction/classification claims visible.

## Decision

Add a separate represented-output audit and a fresh-input disposable mesh
candidate constructor. The generic graph audit treats all diagnostic fields as
untrusted. The source-bound audit rebuilds the result from current immutable
sources and checks graph/provenance equality; copied digests or completion flags
cannot authorize output. The mesh constructor calls that source-bound path.

Use the numerical contract's candidate thresholds as **diagnostic engineering
limits** for this audit:

```text
L = max(source AABB diagonals, 2^-149)
M = max(L, absolute source coordinates)
U = maximum finite-neighbor binary32 source-coordinate spacing
B = max(2U, 128*eps64*(M+L), 1e-12*L)
D_feature = 8B
D_merge = 2B
```

These limits do not replace G1 `tau`/`tau/8`, create exact predicate epsilons,
or permit distance-based welding. Actual Rust f64-to-f32 conversion determines
the stored coordinates. Require finite round trips within the recorded budget,
distinct symbolic features, represented f64/f32 surface checks, and explicit
refusal of unresolved intersections or feature separation.

At positive and negative binary32 extrema, use the finite neighbor toward zero
when the outward neighbor is infinite. At zero and subnormal coordinates use
the actual `2^-149` spacing. Bounds, products, pair work, and scratch allowances
have separate checked limits. The audit reports its work; weighted geometry
accounting is not a process RSS or allocator peak guarantee.

The disposable candidate reserves an all-new contiguous target-local ID range:
canonical vertices first, result triangles second. Check the entire range and
the following allocator watermark before issuing an ID in the candidate.
Success consumes no persisted source IDs; failure returns no candidate.
Preserve source face/fan/fragment lineage, per-corner UVs and material slots;
clear authored corner normals. Revalidate the actual rounded Mesh and qualify
its represented solid from scratch, rather than trusting f64 topology flags.

Source reconstruction limits must agree between candidate construction and
audit replay. A mismatch is an explicit error rather than silently widening a
caller-provided work cap. Rounded-solid work has its own limits because the
candidate can contain more triangles than either source.

## Qualification boundary

The result and output audit remain separate evidence records. The candidate
contains an actual f32 `Mesh`, its fresh f64 result, output audit, rounded-solid
qualification, and disposable ID allocation plan. It is not installed in a
scene or exposed by a public modifier/command.

`binary32_candidate_checked` records successful candidate conversion and
represented Mesh/solid checks. `complete` describes that bounded procedure.
Neither establishes ideal-CSG equivalence. Keep `output_geometry_qualified`
and `propagated_error_certified` false until rigorous event, classification,
and conversion error propagation plus the complete output contract are proven.
Do not interpret this decision as approval to close G0/G1/G2/G3 or to enable a
public Boolean workflow.

## Required evidence and next gates

Independent checks must inspect the returned rounded geometry, analytic volume,
membership, incidence, UV/material lineage, allocator boundaries, source
immutability, fresh-process replay, precision collisions, and a closed graph
with a known strict self-intersection. Adversarial review covers shared contacts,
feature gaps, work/byte caps, cancellation, and caller-mutated provenance.

Remaining work includes rigorous propagated intervals, complete declared
numerical/contact coverage, responsive upstream cancellation, measured resource
qualification, and scene-aware modifier dependencies/cache/transactions. The
public human and agent surfaces must ultimately consume that same qualified
evaluator. See the [implementation plan](../acceptance/GENERALIZED_BOOLEAN_IMPLEMENTATION_PLAN.md)
and [numerical contract](../acceptance/GENERAL_BOOLEAN_NUMERICAL_CONTRACT.md).
