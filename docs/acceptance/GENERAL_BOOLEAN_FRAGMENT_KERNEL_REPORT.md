# G2 constrained fragment construction

Prepared: 2026-11-04. Scope: **Rust diagnostic fragment arrangements, with no
general Boolean mesh, scene command, or modifier.** Integration validation is
recorded separately from the implementation assertions below.

`general_boolean_fragment_ledger` rebuilds the source and transverse-event
ledgers from immutable meshes. Serialized diagnostics cannot authorize work.
The candidate retains each source triangle, original corner IDs, material slot,
canonical event IDs, source-boundary and intersection constraints, barycentric
coordinates, per-corner UVs, and actual triangular fragment loops. No persisted
component IDs are reserved.

The separate same-source audit and source-shell qualifier are not implicitly
run by this constructor. `complete` means that all diagnostic source triangles
received a checked local arrangement; it does not certify either input as an
occupied solid. G3 consumption must require fresh source-solid qualification.

## Construction boundary

Spade 2.15.0 is pinned as the constrained triangulator. The wrapper uses a local
normalized `(beta, gamma)` frame, checks coordinate validity before insertion,
and never passes world coordinates into Spade. The dependency and transitive
license notices are retained under `docs/licenses/`. The complete decision is
tracked separately in decision 0046.

Original triangle corners have typed `SourceCorner` identity. Every cut vertex
has typed `Event` identity resolving to the canonical G1 point. Shared original
edges and persisted face-fan diagonals receive the same incident event IDs.
Corner UVs remain local to their source triangle, so geometric event reuse
cannot erase a UV seam or select an adjacent face's material.

An event with proved source-edge support may use paired complementary edge
weights in the normalized frame. This makes an opposite-edge event exactly
collinear for adaptive predicates even when an independently rounded `(1-t,t)`
pair would not be. The published 3D point remains the canonical event point.
The sum of event construction error, frame reconstruction residual, and frame
arithmetic allowance must remain at most `tau/8`; the frame records its maximum
combined error. Unsupported interior events near an edge are rejected instead
of receiving edge support from distance.

Constraints are split at existing canonical vertices before triangulation.
Unresolved crossings, duplicates, overlaps, T junctions, near-distinct local
vertices, ill-conditioned frames, dropped constraints, and unresolved slivers
fail explicitly. The wrapper verifies directed edge incidence, constraint
retention, pairwise fragment non-overlap, and complete normalized source area.
The entire original triangle is retained, including the interior of every cut
loop; solid membership belongs to G3.

## Limits and atomicity

Separate positive limits govern local vertices, split constraints, emitted
fragments, wrapper planar tests, and checked geometry accounting. Their default
values are 524,288 vertices, 1,048,576 constraints, 524,288 fragments,
4,194,304 planar tests, and 512 MiB of weighted accounting. Inherited source and
event limits apply independently.

The geometry-byte value is a deterministic weighted model covering candidate
records and scratch allowances. It is neither a measured allocator bound nor
peak process RSS; dependency-internal work is also not an exact wrapper planar
test count. Source meshes and allocators remain unchanged on success or failure,
and no partial ledger is returned after an overrun.

## Verification and remaining gates

Focused production tests cover a transverse tetrahedron, a closed internal cut
loop, shared edges, record reordering, sparse source IDs, per-triangle UVs,
material lineage, immutable sources, unsupported contacts, and exact versus
cap-minus-one failures. Independent adversarial fixtures also cover non-dyadic
edge parameters, disconnected internal loops, nested cavity loops, and source
quad attributes. Independent oracle controls reject deliberately overlapping,
incomplete, duplicated, or nonconforming fragment arrangements.

Full workspace integration passes 710 Rust tests, zero failures, and 15 ignored
across 73 suites. Formatting, workspace compilation checks, and strict Clippy
pass; the runner/verifier guards pass 36/36. The current validation record is
`artifacts/validation-g2-fragments-20261104.json`; the successful Rust log is
`artifacts/rust-g2-fragments-20261104-r3.log`. Earlier disk-full and interrupted
attempts are retained separately and are not successful test evidence.
Source identities and later build/package checks belong to that record; this
report does not infer production success from hand-built oracle controls alone.

Release compilation, generated APIs, and release-backed Python also pass
(286 cases, 284 passed, two opt-in skips). The existing four-family regression
smoke passes 512 scheduled cases and 2,048 evaluations; all reports/logs and
current source/executable identities verify with zero findings. That campaign
does not yet exercise G2 construction. New-fragment qualification comes from
the focused API/oracle/adversarial tests, not from the smoke case count.

The combined G0/G1/G2 gates remain open until the entire declared numerical and
adversarial scope is qualified. Cooperative cancellation, broad extreme-scale
and near-parallel coverage, publishable binary32 coordinates and propagated
error bounds, and complete deterministic permutation coverage remain required.
G3 must still classify against occupied solids, stitch shared geometry, and
qualify a closed result. G4–G7 still require scene dependencies, modifier and
human/agent workflows, lifecycle tests, sustained fuzzing, and release evidence.
