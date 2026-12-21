# Axis-aligned box Boolean kernel — 2026-11-04

The shared core now implements `boolean_axis_aligned_boxes(left, right,
operation)` for `BooleanBoxOperation::{Union, Intersection, Difference}`.
This is an executable overlapping-solid slice. General CSG for arbitrary
polygon meshes, rotated boxes, and self-intersecting sources remains open.
The existing `boolean_preflight` and `boolean_union_disjoint` retain their
original behavior, including conservative overlap rejection.

## Geometry and error contract

The new kernel verifies each operand as a real axis-aligned solid: eight
distinct positive-ID corner vertices, six outward-oriented quad sides, all
eight combinations of bounds, and all six box planes. It does not approximate
an arbitrary input by its bounds. Mesh validation also checks source attribute
maps, allocator validity, topology, and finite geometry. Sparse IDs and source
storage order do not change the generated geometry.

The arrangement uses at most four exact source coordinates per axis and at
most 27 rectangular cells. Each retained cell emits a quad only beside an
unoccupied neighbor. Global coordinate keys weld shared corners and preserve
matching edge segmentation, so adjacent output patches contain no T junctions.
Every generated candidate must pass strict editable-mesh validation and have
zero boundary edges before it is returned.

Empty intersection/difference is an `invalid_argument` error containing
`empty result`; it does not delete or replace an operand. Boundary-only face,
edge, and point contact is rejected, including near-contact. Exact coincident
planes are supported, so identical-box union and intersection succeed while
identical-box difference is empty. Distinct source planes separated by no more
than the operation tolerance are rejected rather than snapped together.

The reported tolerance is `max(1, largest operand axis extent) * 1e-6`.
Predicates use `f64` values converted from source `f32` coordinates. No computed
intersection coordinate is needed for this box slice: every generated vertex
uses an original source-plane coordinate. Extremely thin or numerically
unrenderable fragments may still fail strict mesh validation with a structured
error. Neither operand is mutated on success or failure.

## Topology, identity, and attributes

Cells are emitted in lexicographic X/Y/Z order, then side faces in axis/side
order. Fresh vertex and face IDs use checked allocation starting at the left
operand's existing allocator watermark. The result includes a source operand,
source face ID, and reversal flag for every emitted face. The output preserves
the source material-slot index for later scene-level material remapping.

Source UV0 is interpolated bilinearly on the source rectangular quad in its
original corner order. UVs remain per-face-corner, so seams remain independent.
The result does not claim a seamless UV unwrap or unchanged fan-triangulated
appearance for a non-affine source quad UV map. Missing source UVs remain
missing for that face. Corner normals are cleared explicitly, and
`corner_normals_cleared` reports this policy. New faces therefore use current
geometric normals rather than stale source corner normals. On ordered
difference, tool faces are reversed and their UVs follow their actual generated
corner order.

The kernel deliberately retains coplanar cell patches rather than dissolving
them. Counts are therefore the stitched arrangement counts, not minimum box
counts for all outputs:

| fixture/result | vertices | edges | quads | triangles | boundary edges | volume |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Canonical overlapping cubes: intersection | 8 | 12 | 6 | 12 | 0 | 4 |
| Canonical cubes: either ordered difference | 8 | 12 | 6 | 12 | 0 | 4 |
| Canonical cubes: union | 16 | 28 | 14 | 28 | 0 | 12 |
| Outer `[-2,2]^3` minus inner `[-1,1]^3` | 64 | 120 | 60 | 120 | 0 | 56 |

The cavity result has an outward outer shell and an inward inner shell. Its
divergence volume is `64 - 8 = 56`; requiring a positive signed volume for
each disconnected surface shell would incorrectly reject that physical cavity.
The independent test oracle checks oppositely oriented two-use edge incidence
and signed total volume. Mesh validation additionally checks connected vertex
fans. A cutter spanning two target dimensions can produce multiple separated
solid components, each with outward boundary winding.

## Verification

`cargo test -p ezee-core --test boolean_boxes --test
boolean_intersection_contract --test boolean_union --test boolean_preflight
--no-fail-fast` passes **16 tests, zero failed, zero ignored**.

The seven `boolean_boxes` cases cover transverse intersections; nested cavities;
coincident and disjoint semantics; split differences; bilinear UV, material,
and reversal provenance; sparse/reordered IDs; deterministic serialized result
round-trips; contact/rotation rejection; checked allocator exhaustion; and
unchanged source serialization. A bounded 125-offset sweep exercises all three
operations against analytic overlap volumes and independent edge incidence.

The previously ignored overlapping-cube hand-off test is now active and calls
the production kernel. Both tests in `boolean_intersection_contract` pass,
including the retained guard on the legacy disjoint API. The seven legacy
preflight/union tests also pass.

This evidence does not close arbitrary-mesh CSG, long-running fuzz/sanitizer,
native OS-input, accessibility-reader, performance, or public-alpha gates.
