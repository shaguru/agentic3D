# General Boolean numerical and event contract

Date: 2026-11-04. Status: **numerical/event sub-contract frozen; full G0/G1
remain open.** Decision 0046 selects constrained triangulation for bounded G2
diagnostics; binary32 output quantization remains open. This document separates
implemented source/f64 event diagnostics from proposals for a future Boolean mesh. No general mesh command
or modifier is exposed by these APIs.

The diagnostic fragment wrapper uses normalized barycentric coordinates and
retains canonical G1 points. Symbolic source-edge support can authorize paired
complementary local edge weights, with total event construction error plus
frame reconstruction residual and arithmetic allowance limited to `tau/8`.
The serialized frame records `max_combined_event_error`. This is a guarded f64
construction boundary, not a binary32 output proof or source-solid certificate.
See [decision 0046](../decisions/0046-general-boolean-constrained-triangulation.md)
and [the fragment report](GENERAL_BOOLEAN_FRAGMENT_KERNEL_REPORT.md).

## Implemented source and predicate boundary

Persisted positions are finite IEEE-754 binary32 (`f32`) values, promoted
exactly with `f64::from`. Adaptive `robust::orient2d`/`orient3d` signs concern
those represented values. They recover neither pre-storage real coordinates nor
features already rounded away. The independent predicate tests include finite
binary32 subnormal, minimum-normal, unit, and maximum exponents; this does not
mean every such coordinate scale passes editable-mesh or construction gates.
Decision 0044 records the pinned dependency and license.

The current source gate also requires valid finite attributes, no orphan
vertices, strict planar/convex editable faces, locally closed manifold topology,
nondegenerate rendered fan triangles, and sufficiently positive total signed
volume. It retains the persisted first-corner fan: source face IDs and triangle
indices are provenance, and only existing corner IDs are used. A polygon that
passes the editable planarity tolerance is not assumed to have one mathematically
exact plane; its actual fan-triangle positions are authoritative.

The ordinary source ledger keeps `self_intersections_checked=false`. The opt-in
surface audit checks same-source triangle contacts; source-solid qualification
is a further separate API, not a silent upgrade of that ledger.

## Implemented f64 event distance and error guards

For source AABB diagonals `dL` and `dR`, the implemented event scale is:

```text
tau = max(dL, dR, 1) * 1e-9
E_guard <= tau / 8
minimum distinct unresolved event separation > tau
minimum transverse segment length > tau
```

`tau` is an absolute distance in source-coordinate units. It is not a
predicate epsilon. A source predicate can prove a nonzero side while its f64
construction is rejected as unresolved at `tau`.

`general_boolean_intersection_ledger` rebuilds the diagnostic ledger from fresh
source meshes; caller-mutated/deserialized pair classes cannot authorize a cut.
Its guarded construction checks finite normals/signs/parameters, a denominator
larger than its error estimate, an interior edge ratio, positive resolvable
segment width, finite barycentric coordinates, and supported endpoint
provenance. The point-error estimate and endpoint-contributor agreement must fit
`tau/8`. Near-boundary barycentric values without exact cut support reject.

Exact source endpoint support comes from zero orientation signs or opposite-sign
edge crossings. Source-derived signs authorize the kind of construction; they
do not make the resulting division or f64 coordinate exact. Same-key event
contributors must agree within the recorded consistency budget; distinct event
keys within `tau` reject. Distance alone never authorizes a weld. A failed guard
returns `EzeeError::InvalidArgument` with a diagnostic; it must not reclassify
uncertainty as disjoint or return a partial event ledger.

These are implemented engineering guards, not a formal proof that arbitrary
f64 constructions are enclosed by rigorous interval arithmetic. The current
serialized event stores its f64 point, support provenance, and barycentric
values; it does not yet serialize a complete propagated error interval,
all predicate signs, or an output-position f32 round-trip witness. Those stronger
certificates remain requirements for a future splitter/output qualification.

The event ledger now also serializes `construction_error_interval` as a
nonnegative outward-rounded finite-neighbor interval `[0, next_up(error)]` for
each canonical endpoint. Same-key reuse checks the sum of the interval upper
endpoints plus input roundoff, and rejects non-finite, inverted, or overflowing
intervals. This makes the existing endpoint uncertainty explicit and
monotonic; it still does not enclose every line-intersection arithmetic term,
predicate sign, barycentric reconstruction, or binary32 output conversion.

## Implemented event identity and canonicalization

API terms are `GeneralBooleanIntersectionEvent`, `GeneralBooleanSupport`,
`GeneralBooleanSupportKind`, `GeneralBooleanIntersectionSegment`, and
`GeneralBooleanEventLimits`.

A support key is symbolic first:

- vertex: `(operand, vertex_id)`;
- triangle edge: `(operand, min(corner_id), max(corner_id))`;
- triangle interior: `(operand, source_face_id, triangle_index)`.

The edge key intentionally excludes the incident face/triangle index. The same
sorted corner-ID pair is used for persisted-edge and fan-diagonal descriptions;
face/triangle provenance remains in every participant record. Adding a face ID
to a shared-edge key can prevent intended reuse across incident triangles and
requires separate fixture evidence. Conversely, a fan diagonal must not be
reduced to a face-only key: a face alone cannot uniquely identify every endpoint
on an intersection line.

The event key is the lexicographically ordered pair of support keys. Candidate
traversal follows the stable sorted source triangle indices. The f64 line is
normalized and oriented so the first nonzero component in X, Y, Z order is
positive; its parameters order segment endpoints. IDs are allocated in that
deterministic traversal and reused through a B-tree key. They are not currently
allocated by a final event-table post-sort. Output byte identity is promised
for identical persisted IDs/options after storage reordering, not after arbitrary
ID renaming or swapping target/tool provenance.

Every segment retains each participant's own barycentric coordinates, supports,
and UVs even when its endpoint reuses a canonical event ID. The shared event has
one stored f64 point. Global rounded-coordinate strings, proximity-only keys,
and hash/worker scheduling must not determine identity.

The normative same-root requirement is stronger than interval overlap. A
matching edge-plane key must have a unique guarded crossing; a source vertex
needs exact source support; two different supports cannot be equated solely
because their error intervals overlap. Wider transitive equivalence, support
refinement at fan diagonals, and a final canonical event post-sort are future
fragment-graph work. Cases the current conservative key cannot reconcile must
reject rather than improvise a weld.

## Contact, coplanar, containment, and empty policy

The diagnostic classes remain `disjoint`, `transverse`, `coplanar_overlap`,
`tangent`, and `ambiguous`. The current event constructor skips disjoint pairs,
constructs only transverse segments, and rejects every coplanar/tangent/ambiguous
pair. Thus an ordinary solid intersection can still be rejected if a triangulated
pair has endpoint contact. A pair-level tangent is not proof of standalone solid
tangency; any future relaxation must prove the shared event graph, not ignore it.

| Case | Frozen semantic policy |
| --- | --- |
| Positive-length transverse pair | Construct only if the f64 guards and work caps pass. |
| Cross-operand point/edge tangency | Unsupported contact; do not call it disjoint. |
| Positive-area coplanar overlap | Unsupported in the general path. The existing box coincident-plane API keeps its separate contract. |
| Ambiguous construction | Explicit failure, never an empty result or approximate fallback. |
| Qualified disjoint intersection | Future structured empty-result failure; no placeholder mesh or persisted IDs. |
| Difference completely consumes target | Same empty-result policy. |
| Nonempty intersection equals target | Valid containment reference result after qualification; it is not empty. |
| Qualified disjoint union | Future disconnected closed components, subject to output qualification. |
| Nested source shells | Opt-in solid qualification must prove depth and alternating winding; inward cavity shells are valid. |

Contact/coplanar/ambiguity rejection takes precedence over an empty inference.
Tangent intersection has analytic volume zero but reports unsupported contact.
The semantic labels above do not introduce new public error variants: the current
pure Rust APIs use `InvalidArgument`. Empty-mesh lifecycle support remains a
separate future decision.

## Implemented work and source-solid qualification limits

| Counter | Default cap |
| --- | ---: |
| source triangles per operand | 16,384 |
| cross-ledger primitive overlap tests after X sweep | 1,000,000 |
| retained cross-source candidate pairs | 1,000,000 |
| non-disjoint diagnostic pair entries (`max_ledger_events`) | 262,144 |
| constructed transverse pairs | 262,144 |
| f64 canonical endpoint events | 524,288 |
| event participants | 1,048,576 |
| close-event checks | 1,048,576 |

The implemented inclusive X sweep preserves stable sorted candidate content.
`max_aabb_tests` counts actual primitive overlap tests for X-overlap candidates,
not all Cartesian pairs. Independent checks compare raw-bound Cartesian results
across 64 rotations and inclusive ties, exercise a 1,536-by-1,536 triangle case
below 20,000 primitive tests, and check misses and exact caps. These checks are
broad-phase evidence, not event/output qualification. The same-source audit has
separate all-unordered-pair, candidate, and finding caps; it does not inherit
X-sweep counter semantics.

`GeneralBooleanSolidLimits` separately embeds the source audit and defaults to
256 shells, 65,536 ordered distinct-shell containment queries, 1,000,000
ray/triangle tests, and at most 16 attempts per containment query. Axis rays
precede a fixed oblique direction sequence. Edge/vertex/coplanar ray ambiguity
retries; exhaustion rejects. The represented finite ray endpoint must be outside
the complete source bounds. Exact predicates classify that represented segment,
not an ideal unrounded infinite ray. Shell-volume measurement carries its own
roundoff bound; uncertain sign rejects. This is bounded conservative source
qualification, not a promise that every valid arbitrary-scale shell succeeds.
The ordinary ledger/audit flags remain unchanged by a separate successful call.

All counters use checked arithmetic; overruns reject before a partial result
escapes. Source meshes remain immutable. Scene revision/history/redo/selection
and persisted allocators must be preserved by later scene integration; the pure
APIs here do not create a scene transaction.

## Bounded binary32 output audit: implemented evidence, not G3 closure

A future output stage must prove that different f64 events remain distinct when
stored as f32. Exact source signs and the G1 `tau` guard do not prove that.
For review, define `L=max(dL,dR,2^-149)`, `M=max(L,max_abs_source_coordinate)`,
and `U` as the largest finite-neighbor f32 spacing over all source coordinates.
At zero/subnormals use `2^-149`; at `f32::MAX` use its finite lower neighbor,
not infinity. One candidate output budget is:

```text
B = max(2*U, 128*2^-52*(M+L), 1e-12*L)
D_feature = 8*B
D_merge = 2*B
R32(p) = norm(p - f64(f32(p)))
```

These quantities are now computed by the bounded output audit as engineering
thresholds. `B` can be much larger than G1 `tau`; it never relaxes the
implemented `tau/8` guard. `D_merge` never authorizes distance-only welding.
The audit requires finite downcast/round-trip at most `B`, distinct nonincident
features at least `D_feature`, and explicit rejection of collapsed events.
Incident/equal supports use symbolic shared-contact proofs. Translation can
increase f32 spacing and make a stored feature unsupported. Extreme finite f32
inputs can pass predicate tests yet fail mesh, conditioning, or output checks.

The bounded audit also records a construction allowance for constructed events,
checks f64 and rounded f32 topology/embedding, and requalifies the rounded Mesh
from scratch. It does not serialize or certify complete propagated error
intervals; the thresholds remain engineering evidence and cannot close G3. The
manifest records both implemented `tau` evidence and this bounded output audit
so they cannot be conflated.

The output audit now also records `max_roundtrip_interval_bound`, the largest
Euclidean radius assembled from finite neighboring binary32 values around each
stored coordinate. Each coordinate's actual `f64 -> f32 -> f64` error must fit
that local finite-neighbor interval (with a small f64 arithmetic allowance),
before the existing construction allowance and global `B` budget are applied.
This catches an inconsistent round-trip witness independently of the aggregate
budget. It remains a represented-quantization witness: it does not enclose the
intersection construction, classification, topology, or source-predicate error,
so `roundtrip_interval_checked` does not authorize either publication gate.

The f64 result now records three additional bounded witnesses:
`classification_error_bound` is the largest conservative near-surface distance
uncertainty used by fragment samples, `stitching_error_bound` is a finite
represented-coordinate arithmetic envelope for result assembly, and
`propagated_error_bound` aggregates those distances into a conservative
volume-scale allowance alongside the measured shell-volume error. The result
sets `propagated_error_checked` only after finite/index/aggregate checks pass.
These values are deterministic diagnostics; they do not enclose robust
predicate signs, intersection construction divisions, ray classification, or
topological set-membership error. `propagated_error_certified` therefore remains
false until those missing terms have independent interval evidence.

The aggregate witness now uses outward-rounded non-negative intervals for each
addition and multiplication in the stitching and volume-scale terms. Finite
neighbor `next_up`/`next_down` expansion preserves an ordered enclosure and
rejects non-finite endpoints or arithmetic overflow before the result is
published. This is a stronger arithmetic propagation witness for the already
bounded inputs; it still does not supply the missing predicate, construction,
classification, or topological intervals and cannot authorize either
publication gate.

The represented feature scan now records an outward-rounded interval witness
for every distinct output-vertex pair across both f64 and rounded f32
coordinates. `min_vertex_separation_lower_bound` is the smallest conservative
lower endpoint and `max_vertex_separation_interval_width` records the largest
roundoff envelope; malformed or overflowing distance intervals reject before
the feature gate. This is a bounded vertex-separation witness only. Vertex-face
and edge-edge separation still use their existing conservative lower estimates,
so `vertex_separation_interval_checked` does not certify the complete feature
matrix or authorize output publication.

The shell-volume ambiguity allowance now uses the same outward-rounded
interval path before the final occupied-volume comparison. Measured shell
error and the `shell_count * epsilon * sum(abs(shell_volume))` arithmetic term
are accumulated as separate non-negative intervals, so scalar summation cannot
round below the represented bound. Non-finite shell volumes, negative shell
error witnesses, and interval overflow reject the diagnostic result. This
extends enclosure to the final shell-measurement aggregation only; it does not
certify signed-volume cancellation, shell membership, or predicate error.

The fragment sample classifier now builds its distance uncertainty as an
outward-rounded interval from the tolerance term and coordinate-magnitude
roundoff term before using the upper endpoint for its conservative near-surface
refusal. Invalid, negative, non-finite, or overflowing inputs reject before
classification. The interval encloses the existing represented distance guard;
it does not enclose robust orientation signs, ray-crossing decisions, or the
nearest-surface construction itself, so it remains evidence rather than a
`propagated_error_certified` gate.

## Constrained triangulation and later result gates

No constrained-triangulation dependency or complete fragment algorithm is
selected here. Full G0 remains open. A separate decision must select and
license-review an algorithm for a planar constraint graph with shared event
segments, multiple loops/holes, robust orientation, deterministic tie rules,
and checked resource accounting. A plain fan or unconstrained triangulation is
not a substitute. No constrained-fragment code is claimed by this decision.

The splitter's proposed 524,288 fragments, 256 MiB candidate accounting, and
depth 64 must be frozen with that decision. G2/G3/G4 still require exact shared
edge segmentation, complete fragment coverage without overlap, solid
classification, stitching, f32 output checks, and independent output topology.
UVs must derive barycentrically per original source triangle with seams intact;
difference reverses operand cut-surface winding; initial corner normals clear.
Volume identities are necessary future diagnostics, not topology proofs:

```text
V(union)+V(intersection)=V(left)+V(right)
V(left-right)+V(intersection)=V(left)
```

The fixture manifest freezes categories and analytic targets. It is not a claim
that all fixture meshes exist, all proposed budgets are implemented, or general
Boolean operations are ready for users or agents.
