# General Boolean transverse event ledger

Date: 2026-11-04. Status: **implemented G1 diagnostic slice; Boolean result
construction remains open**.

`general_boolean_intersection_ledger` in
`crates/ezee-core/src/boolean_intersection.rs` consumes two borrowed meshes,
recomputes the validated G0 source/pair ledger, and emits guarded transverse
intersection segments. The result contains event points and source provenance;
it does not split faces, weld meshes, classify fragments, stitch loops, or
return a Boolean mesh. A caller cannot authorize construction by modifying a
serialized pair classification because the source ledger is rebuilt from the
meshes on every call.

## Event contract

- Only `transverse` pair records are constructed. `coplanar_overlap`,
  `tangent`, and `ambiguous` contacts return an `invalid_argument` before an
  event ledger escapes.
- Each segment has two positive-length endpoints, left/right barycentrics,
  per-participant source face/triangle records, canonical boundary supports,
  and optional interpolated UV0 values. Sources are borrowed and remain byte
  equivalent on success and failure.
- A support key is `Vertex(operand, source_vertex_id)`,
  `Edge(operand, min_corner_id, max_corner_id)`, or
  `Triangle(operand, source_face_id, triangle_index)`. Face and triangle
  provenance remains on the participant record; source vertex/edge keys are
  shared across incident fan triangles.
- Event IDs are allocated deterministically while candidates are traversed in
  the G0 canonical order. A repeated symbolic support pair identifies the
  intended unique root; summed construction-error and roundoff estimates check
  consistency before its ID is reused. These estimates are not a certified
  root proof. Distinct support keys at an indistinguishable position are
  rejected rather than welded.

## Numerical and root guards

Source plane signs use the adaptive `robust::orient3d` predicate. Cut ratios,
line projections, barycentrics, and point errors are computed in `f64` with
normal-conditioning and input-roundoff estimates. A cut whose estimated error
exceeds `tau/8` is rejected. Endpoint parameters are selected directly from
the authoritative low/high cut contributors; proximity to another cut never
creates a support. A nearby opposite contributor is rejected unless both
contributors are the same represented source vertex with identical coordinates.
This intentionally conservative rule leaves general edge/edge and
vertex/edge coincidence proofs for a later exact support-intersection stage.

When an event ID is reused, all participant barycentrics are recomputed against
the stored canonical point and must reconstruct that point within the same
guard. Interior participants must have strictly positive barycentrics with a
triangle-local altitude margin; a negative or boundary-near coefficient cannot
be relabeled `TriangleInterior`.

## Limits and atomicity

`GeneralBooleanEventLimits` bounds transverse pairs, unique events, event
participants, and close-point tests. Counters use checked arithmetic. The
focused event/participant-cap fixtures accept the exact observed count and
reject one less before returning a partial ledger; pair/close-test limits have
separate exhaustion fixtures. The default limits are finite and intentionally
conservative. Full boundary qualification across all limits remains open.

## Focused evidence

```text
cargo test -p ezee-core --lib boolean_intersection --no-fail-fast
5 passed

cargo test -p ezee-core --test boolean_intersection_ledger --no-fail-fast
6 passed

cargo test -p ezee-core --test boolean_event_analytic_oracle --no-fail-fast
2 passed

cargo clippy -p ezee-core --test boolean_intersection_ledger -- -D warnings
passed
```

The focused integration suite covers transverse tetrahedra, deterministic
storage reordering and sparse IDs, source-edge key reuse, UV interpolation and
missing UVs, unsupported contacts, exact and one-below event/participant caps,
and atomic rejection. The independent analytic suite checks translated and
non-axis-aligned affine tetrahedra against known crossing points, barycentrics,
UVs, source-edge identities, reuse counts, and source immutability.
Five private regressions cover nearby distinct source roots, equal rounded
edge points without an exact same-root witness, negative/over-one interior
barycentrics, same-key construction-error consistency, and distinct-key
no-welding behavior.

## Explicit open boundaries

This ledger is not a CSG result and does not prove shell containment, absence
of distant source self-intersections, inside/outside fragment classification,
intersection-loop stitching, robust triangulation, material conflict policy,
modifier evaluation, or scene/API exposure. General coincident edge/edge and
vertex/edge endpoint roots currently reject conservatively. Those are later
qualification and construction milestones; no completion claim is made for
generalized Boolean modeling.

Fan-diagonal identity and ordering beyond the exercised triangle fixtures,
extreme and nearly parallel numerical configurations, and complete `f32`
output representability remain open qualification boundaries. No `f32`
Boolean output is constructed by this stage.
