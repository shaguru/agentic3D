# 0045: General Boolean construction distance and event identity

Date: 2026-11-04. Status: **numerical/event sub-contract frozen; full G0/G1
remain open.** Constrained-triangulation selection and f32 output quantization
remain separate open decisions.

Supplement: [decision 0046](0046-general-boolean-constrained-triangulation.md)
now selects pinned Spade for bounded diagnostic fragments, with separate
licensing, normalized-frame, deterministic-insertion, and accounting evidence.
The original event sub-contract below is preserved. Full stage qualification
and f32 output remain open.

## Context

The source ledger records stable fan triangles, adaptive source signs,
broad-phase candidates, and conservative pair classes. G1 now adds guarded f64
intersection segments and support-based endpoint reuse. The separate solid
qualifier checks bounded source-shell containment and winding. These are pure
Rust diagnostic/qualification APIs; none returns a Boolean mesh, fragment
triangulation, scene command, or modifier.

Exact signs alone cannot certify division, constructed coordinates, or their
f32 storage. Event identity also needs source support: two nearby points may be
distinct surfaces, while one edge cut can be encountered by incident triangles.

## Frozen implemented boundary

Adopt the implemented boundary documented in
[the numerical contract](../acceptance/GENERAL_BOOLEAN_NUMERICAL_CONTRACT.md):

1. Finite persisted f32 values promote exactly to f64. The adaptive predicate
   sign concerns those represented values, not pre-storage geometry. The source
   validator and conditioning gates can reject scales that predicate tests cover.
2. The f64 event tolerance is `tau=max(dL,dR,1)*1e-9`; the implemented point
   construction/endpoint-agreement budget is `tau/8`. Distinct unresolved event
   keys within `tau`, unresolved short segments, unsupported support, non-finite
   work, and failed denominator/barycentric guards reject explicitly.
3. Event support keys are operand plus source vertex ID, sorted source edge
   corner IDs, or face ID/triangle index for a triangle interior. Incident
   face/triangle provenance remains in participant records; it is excluded from
   a shared edge key. IDs are allocated in stable candidate traversal and reused
   via a B-tree key, not a final event post-sort. Distance never supplies identity.
4. The event constructor rebuilds source diagnostics from fresh meshes, skips
   disjoint pairs, constructs transverse segments, and rejects every tangent,
   coplanar-overlap, or ambiguous pair. It does not trust caller-edited pair
   classes. Semantic unsupported/empty labels currently map to structured
   `InvalidArgument` diagnostics; no new scene protocol is introduced here.
5. The deterministic inclusive X sweep returns the same required candidate
   content while `max_aabb_tests` counts actual X-overlap primitive tests. The
   source audit and solid qualifier retain separate budgets and evidence.

The manifest freezes fixture categories and analytic targets, not successful
execution of all fixtures:
[GENERAL_BOOLEAN_FIXTURE_MANIFEST.json](../acceptance/GENERAL_BOOLEAN_FIXTURE_MANIFEST.json).

## Future requirements and explicit non-decisions

The future output proposal `B=max(2*U,128*eps64*(M+L),1e-12*L)`, with minimum
feature separation `8B`, is recorded for review only. It can exceed current
`tau`, so it must never replace or relax G1 `tau/8`. No current event record
claims a rigorous propagated interval or a finite/distinct f32 output proof.
G3 quantization remains open.

A future splitter must prove same-root support equivalence; overlapping error
intervals alone are insufficient. Fan-diagonal refinement, wider transitive
identity, and any final event post-sort require explicit fixtures. It must not
silently add face IDs to shared-edge keys and break incident reuse, nor reduce
all fan-diagonal endpoints to an ambiguous face-only key.

No constrained-triangulation dependency/algorithm is selected by this ADR.
Full G0 remains open until a separate reviewed decision covers a canonical
planar constraint graph, multiple loops/holes, deterministic constrained
triangulation, robust orientation, license review, and checked work accounting.
Fragment caps of 524,288, 256 MiB accounting, and depth 64 remain proposals.
No result may be published by dropping constraints, deleting slivers, or
heuristically filling holes.

The first general result contract rejects unsupported tangency/coplanarity and
ambiguity before inferring emptiness. A qualified empty intersection or consumed
target is an explicit empty-result failure until a separate empty-mesh lifecycle
exists. A nonempty intersection equal to the target is valid, not empty.
Existing box coincident-plane behavior remains a separate stable contract.

## Independent rationale

Binary32 storage is the source of truth. Its exact f64 promotion permits exact
source signs, but it does not undo lost features. The G1 distance budget is an
engineering acceptance guard for f64 segments. It is intentionally separate from
a future f32 output budget, which must account for translation-dependent ULPs,
conditioning, and actual round-trip displacement.

A support key constrains which root is intended. Nearness can reject a
construction but cannot prove equality. This avoids accidentally joining two
close surfaces. Source face/triangle provenance is retained separately so a
shared source edge can have one event and independent corner UVs. Stable
candidate traversal makes current IDs independent of array/map iteration and
allocator magnitude; a stronger future canonicalization must preserve that
property.

The conservative contact policy exposes unsupported geometry. A diagnostic
triangle-pair tangent can arise on an otherwise transverse solid intersection;
G1 currently rejects it rather than assuming a valid event graph. A later
relaxation must prove that graph. Likewise, ray edge/vertex ambiguity retries a
fixed sequence and rejects on exhaustion instead of assigning arbitrary inside
status. Those failures are deliberate bounds, not claims that every valid solid
is supported.

## Verification scope and open checklist

- [x] Freeze represented-source exact-sign versus guarded-f64 boundary.
- [x] Freeze implemented `tau`, `tau/8`, close-event policy, support keys, and
  deterministic candidate-traversal identity semantics.
- [x] Freeze fixture categories and analytic reference expectations.
- [ ] Complete independent G1 event-construction/oracle qualification.
- [ ] Select/license-review constrained triangulation and freeze fragment caps.
- [ ] Prove fragment coverage, shared segmentation, classification, and stitching.
- [ ] Freeze and implement f32 output/error propagation and quantization.
- [ ] Qualify complete result topology, attributes, failure atomicity, and replay.
- [ ] Add scene/modifier/human/agent surfaces and release acceptance.

The checked items are documentation sub-decisions. They close neither full G0
nor G1 nor the generalized Boolean roadmap requirement. Current focused tests
must be cited by their owning implementation reports; the fixture manifest does
not relabel diagnostic evidence as a complete result qualification.
