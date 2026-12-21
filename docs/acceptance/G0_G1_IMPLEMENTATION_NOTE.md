# General Boolean G0/G1 implementation note — 2026-11-04

This note records the bounded groundwork currently implemented in
`crates/ezee-core/src/boolean_general.rs`. It is a qualification and ledger
slice; it does not construct a Boolean result, split faces, stitch loops,
classify fragments inside a solid, evaluate shell containment, or add a scene
command/modifier.

## Source records

`general_boolean_ledger(left, right, limits)` first validates each source with
the existing strict editable mesh validator, requires a closed manifold,
rejects orphan vertices and malformed per-face attributes, and checks bounded
vertex/face/triangle records before traversing them. Faces are ordered by
positive source face ID and fan-triangulated in the persisted corner order.
Each `GeneralBooleanTriangle` retains operand, source face, triangle index,
corner component IDs, finite f64 positions, optional per-corner UV0, material
slot, and an AABB. The source record carries a deterministic signed volume and
`self_intersections_checked: false`; the ordinary ledger intentionally does not
claim a global solid qualification.

The adaptive `robust` predicates provide exact signs for representable source
coordinates. Constructed f64 plane-line distances, ratios, and projections are
separately guarded with normal-conditioning and roundoff budgets. A sign or
construction that cannot be determined remains `ambiguous`; it is never
silently downgraded to `disjoint`.

## Candidate ledger

Source AABB candidates are ordered by `(left triangle index, right triangle
index)` after source-ID extraction. Each pair is classified conservatively as
`disjoint`, `transverse`, `coplanar_overlap`, `tangent`, or `ambiguous`.
Coplanar positive-area overlap, tangency, and uncertainty remain diagnostics for
the later splitter. The ledger creates no intersection vertex and allocates no
mesh ID. Both sources are byte-equivalent after success or failure.

Default ledger limits are 16,384 triangles per operand, 1,000,000 primitive
AABB tests, 1,000,000 retained candidate pairs, and 262,144 non-disjoint pair
entries. Every counter uses checked arithmetic; source vertices, face records,
attribute maps, low-corner faces, candidate pairs, and ledger events fail with
structured `invalid_argument` before an unbounded traversal or partial result.

## Opt-in same-source audit

`general_boolean_source_audit(mesh, operand, limits, policy)` is a separate
bounded diagnostic. It checks every unordered source triangle pair, including
AABB misses, under its own pair/candidate/finding caps. A pair sharing a source
vertex or edge is counted as prescribed only when the triangle-plane and
projected predicates prove the contact is restricted to that persisted support.
Adjacent triangles with extra overlap are findings; shared IDs alone do not
excuse a crossing. Non-disjoint pairs without prescribed support are recorded
with source face/triangle IDs and their pair class.

`ReportFindings` returns a complete immutable audit record with an exact source
triangle-record BLAKE3 digest, pair counts, candidate counts, finding counts,
and `shell_containment_checked: false`. `RejectFindings` returns a structured
`invalid_argument` error when the bounded audit contains findings. If the finding cap would drop
a further finding, the audit errors explicitly; it never returns `complete:
true` with omitted findings. Pair and candidate caps fail before partial output
escapes. The source's ordinary ledger flag remains false even after a clean
audit so callers cannot mistake this surface check for full CSG qualification.

The audit detects distant transverse/coplanar overlap in a locally manifold
fixture made from two intersecting closed shells, while a clean cube records
only prescribed source topology contacts. It does not yet prove shell
containment, nested cavity orientation, distant self-intersections for every
possible numerical degeneracy, or any output Boolean topology. Those are later
G1/G2/G3 deliverables and remain release gates.

## Focused evidence

`cargo test -p ezee-core --test boolean_general_preflight --no-fail-fast`
passes **11 tests** covering deterministic source/UV/material records, sparse
and reordered IDs, disjoint and rotated pair classes, coplanar/tangent/near
contact diagnostics, malformed/open/non-planar/reversed inputs, source audit
findings and prescribed contacts, an independently folded adjacent-triangle
overlap fixture, independent pair/candidate/finding caps, and
atomic source preservation. Strict focused Clippy and workspace formatting pass.

This evidence is deliberately narrower than generalized Boolean acceptance.
The box kernel and its scene/API surfaces remain the only intersecting Boolean
operation currently exposed to users and agents.
