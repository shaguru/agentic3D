# G3 pure Boolean-result review

Prepared: 2026-11-04. Status: **f64 result-diagnostic prototype reviewed; no general
mesh, binary32 output, modifier, or public command is advertised.**

G3 is the first stage that may eventually return a mesh candidate. It must consume a
successful source-solid qualification and complete fragment ledger, classify
fragments against occupied shells, stitch only canonical event vertices, and
run an independent output qualification before exposing any result. A fragment
arrangement or event ledger alone is not a solid and cannot be used as a public
Boolean operation.

## Required result boundary

The bounded diagnostic surface is
`general_boolean_result(left, right, operation, limits)` plus
`general_boolean_result_with_cancellation(..., &AtomicBool)`. It returns an f64
graph with typed `SourceCorner { operand, id }`/`Event(id)` vertices, source
triangle and fragment provenance, classification decisions, reversed tool-cut
triangles, UV/material lineage, shell/volume inventory, and work accounting.
Its `output_geometry_qualified` flag must remain false until binary32 output,
complete certification, and Mesh-ID lifecycle are implemented. It does not
convert the diagnostic graph to a `Mesh` or reserve IDs.

The proposed pure API should accept immutable left/right meshes plus explicit
source, event, fragment, and result limits. It should rebuild or verify all
upstream evidence from the fresh meshes, then return a typed result record with:

- ordered operation and target/tool operand identity;
- source and event/fragment digests, complete work counters, and a cancellation
  checkpoint record;
- output triangles with source operand, source face/triangle, event/support
  provenance, material slot, UV corners, and reversed tool provenance for
  difference cuts;
- a deterministic component-ID allocation plan separate from the target mesh;
- shell orientation/depth, occupied-volume and independent topology inventory;
- explicit empty, unsupported-contact, ambiguous, work-limit, and cancellation
  failures that publish no mesh or IDs.

The result must not mutate either source or consume target allocator IDs until
all geometry, topology, set-membership, and output-representability checks pass.
The candidate is disposable on every failure. A public command/modifier should
call this pure evaluator only after the same boundary is proven.

The classification sample is a constructed point. A nonzero exact ray/plane
sign at that point is insufficient when its boundary distance lies within event,
frame, or sample arithmetic uncertainty. The diagnostic must require a strictly
interior fragment sample with guarded separation from the opposite boundary,
retry deterministically or reject, and never use a majority vote over ambiguous
samples. A conservative expanded-AABB/plane-distance refusal is acceptable even
when it rejects a valid mathematical configuration.

## Adversarial review matrix

| Area | Required check | Expected contract |
| --- | --- | --- |
| Classification | Samples lie strictly inside each fragment and use qualified-shell parity with cavity orientation. | Boundary/edge/vertex hits retry or reject; AABB/centroid-only or near-integer winding is insufficient. |
| Truth tables | Union, intersection, and ordered target-minus-tool retain/reverse the correct fragments. | Swapping union/intersection is commutative geometrically; difference remains ordered with tool cut surfaces reversed. |
| Shared-edge stitching | Incident fragments sharing a source edge or event reuse one canonical vertex and identical ordered segmentation. | No duplicate vertices, T-junctions, gaps, or same-coordinate distance welds. |
| Shell orientation | Outer depth-zero shells wind outward; odd-depth cavities inward; even-depth islands outward. | Output shell tree and signed occupied volume agree; an inverted or overlapping shell rejects. |
| Provenance | UV seams, material boundaries, source face/triangle, and event support survive welding. | Every output corner has one source barycentric record; corner normals are cleared in the first version. |
| IDs | Repeat with sparse/reordered IDs and allocator watermarks. | Output bytes/provenance are deterministic for identical persisted inputs; failed work consumes no IDs. |
| Empty results | Disjoint intersection, fully consumed difference, and zero-volume output. | Typed `empty_result` failure; no placeholder mesh, history, or allocator changes. |
| Ambiguity/contact | Tangent, coplanar, unresolved event, near-distinct event, and non-finite construction. | Explicit unsupported/ambiguous/numerical failure; never disjoint or approximate output. |
| Limits | Exact cap and cap-minus-one for fragments, output vertices/faces, geometry bytes, and validation work. | Deterministic pre-publication failure with immutable sources/scene state. |
| Cancellation | Cancel after classification, before stitching, and during output validation. | Cooperative cancellation drops disposable state; no partial result or side effects. |
| Transforms | Negative determinant, singular, and translated operands in a future scene wrapper. | Pure evaluator receives already target-local geometry; scene layer rejects singular/mismatched evaluation context. |

The existing dyadic tetrahedra give an independent result-volume oracle. Let A
have axis vertices at zero and two, and B be A translated by `(1/4,1/4,1/4)`.
Their intersection is a tetrahedron of edge intercept `5/4`, so:

```text
V(A) = V(B) = 4/3
V(intersection) = 125/384
V(union) = 899/384
V(A - B) = 129/128
```

The difference must reverse only retained B fragments, including their UV
corner order, while keeping the source operand/face/triangle provenance. These
facts derive from the raw half-space equations rather than production volume
measurement. A common invertible dyadic affine map scales all expected volumes
by its independently computed determinant and gives a non-axis-aligned check.

## Output qualification gates

Before `complete=true`, an independent validator must prove:

1. Every output triangle is finite, nondegenerate, positively oriented in its
   shell, and linked to a source fragment with valid barycentrics/residuals.
2. Every undirected edge has exactly two opposite uses; every vertex has one
   connected incident fan; no duplicate triangles, zero-area faces, T-junctions,
   or dangling constraints remain.
3. Canonical event vertices are reused only for the same symbolic root. Distinct
   supports within the close-feature budget remain distinct or reject. No global
   coordinate weld or rounded key is allowed.
4. Shell containment/orientation is rechecked after stitching, including
   disconnected components, nested cavities, and depth-two islands. The result
   has positive occupied volume separated from its error bound.
5. Operation-specific set membership holds for samples on both sides of every
   stitched surface. Volume identities are necessary diagnostics:

   ```text
   V(union) + V(intersection) = V(left) + V(right)
   V(left - right) + V(intersection) = V(left)
   ```

6. Every constructed position and required feature survives the declared
   binary32 output budget (`B`, `D_feature`, `D_merge`) and finite round trip.
   The current f64 event/fragment `tau` evidence is not output qualification.
7. Serialization, source storage reorder, repeated process replay, and worker
   scheduling produce identical output/provenance bytes for identical inputs and
   options. A renamed component ID is a different persisted input.

## Failure atomicity and G4 consumption

The pure evaluator must preserve both source byte digests on success and failure
and must not receive mutable scene state. A future scene-aware modifier resolves
stable `ObjectId` dependencies at one frame/target, rejects missing/cyclic/
singular dependencies, transforms the tool into target-local space, and passes
only disposable geometry to this evaluator. Cache invalidation covers either
object's mesh, stack, transform, animation, materials, or dependency.

Preview and Apply use the same evaluator. Preview reserves no IDs; Apply commits
one history transaction only after all result checks pass. A failure preserves
the modifier stack, scene revision, selections, allocator watermarks, saved
bytes, redo state, and command journal. Python, CLI, MCP, and native surfaces
must not expose a public general command before these pure and scene guards are
complete.

## Current evidence boundary

The current f64 result module is a bounded diagnostic prototype. Existing box
Booleans remain a separate versioned contract. G3/G4 remain open: no Mesh
conversion, binary32 publication, scene dependency graph, modifier lifecycle,
or public command is enabled.

The prototype now prechecks the ordered shell-pair cap before allocating its
containment matrix, and charges a weighted matrix allowance before allocation.
Its shell-volume measurement uses translated TwoDiff residuals plus all six
determinant-product terms, so cancellation inside a determinant is included.
The review originally identified both missing guards and verified their source
corrections. This is a represented-f64 measurement bound, not an ideal-CSG or
binary32-output certificate. Output self-intersection/feature separation and
full propagated construction error remain unqualified.

The classifier first applies an independent expanded-AABB/supporting-plane
screen for each opposite triangle. The sample uncertainty is
`8*tau + 256*eps64*M`. When the sample is inside that uncertainty-expanded
triangle AABB, a supporting-plane distance within uncertainty plus a
normal/translation error allowance rejects explicitly. Non-finite or zero
supporting-plane normals also reject. This screen does not use projected
barycentrics, so the nearest-point Gram solve cannot bypass it by assigning an
interior projection to an edge region. The subsequent guarded nearest-distance
refusal and exact ray parity remain in place. There is no majority-vote fallback.

The review found one numerical false-clear path: `triangle_distance` used a
normalized Gram solve that could classify a near-plane interior projection as
outside and return an overestimated edge distance. The owner tightened the
conditioning refusal to `1e-8 * (uu*vv + uv^2)`, added a condition-aware
projection allowance, subtracts a conservative distance-error term,
and added private sliver/nonzero-plane-sign regressions. The independent review
accepts this conservative correction for the bounded prototype. A certified
interval closest-distance proof remains open; a future implementation may still
reject more near-parallel cases, but must not accept a point within unresolved
sample/boundary error.

The implemented expanded-AABB/plane screen follows the geometric
necessary-condition argument: a point near a triangle must be within the
expanded coordinate bounds and near its supporting plane. It may reject valid
points whose box overlaps while the point is far outside the triangle. The
current AABB expansion uses ordinary f64 addition/subtraction with the inflated
coordinate allowance, not directed outward rounding, and the plane-error term
is engineering error accounting rather than a formally certified interval.
Therefore the review accepts this independent conservative guard for the
bounded prototype, while directed-rounding/interval certification and wider
extreme/near-parallel/near-boundary coverage remain open. It is not advertised
as a complete certified point-distance oracle.

The cancellation API currently polls only at phase boundaries and final
publication. Cancellation during an individual upstream G0/G1/G2 loop remains
open. Weighted geometry-byte counts account for recorded scratch categories,
not allocator peak/RSS. Deterministic count and preallocation caps remain
separate from runtime memory/performance qualification.

Independent public-API evidence in `boolean_result_adversarial.rs` passes five
cases: dyadic tetra operation volumes and reversed difference UVs;
operand-scoped disconnected union plus explicit empty intersection; nested
cavity winding and consumed difference; pre-cancel plus exact/cap-minus-one
atomic failures; and byte-identical storage reorder replay. The result remains
`output_geometry_qualified: false`. A successful diagnostic graph cannot enable
the general scene/modifier/command workflow before G3 output qualification and
G4 lifecycle evidence exist.

Final read-only review matched `boolean_result.rs` SHA-256
`5818b02dcbc0c9bf6f4da8a70ae66eacbef0ef5d2ea7214d5da76929cf75a2ad`.
No production or test source was changed by this final review pass; central
workspace validation binds its own results to the frozen candidate.
