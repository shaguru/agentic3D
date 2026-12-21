# Generalized Boolean G7 bounded fuzz and resource evidence

## Scope

`boolean_g7_fuzz_resource.rs` is a deterministic fixed-seed campaign over
small tetrahedral fixtures. It varies finite scales from binary32 minimum
positive through very large finite coordinates, disjoint/near-overlap
placements, all three result operations, malformed/non-finite source
mutations, pre-cancellation, and weighted geometry limits.

The campaign catches panics at the public result and candidate boundaries,
replays each case to compare the serialized diagnostic outcome, checks source
mesh immutability, and requires every successful result to remain complete but
unqualified for publication. Refused inputs must return deterministic errors.

## Explicit resource boundary

The campaign is bounded by **24** seeded geometry cases and a **128 KiB**
serialized-outcome cap. Result work is capped at 16,384 output vertices and
triangles, 65,536 sampled/topology/ray tests, 4,096 containment tests, and
8 MiB weighted geometry bytes. Candidate budget cases use a one-byte weighted
geometry cap to verify deterministic refusal.

These are configured work and serialized-case limits. They do not claim
wall-clock latency, peak RSS, allocator behavior, sanitizer coverage, or
coverage-guided fuzzing qualification.

## Acceptance boundary

The campaign must keep `propagated_error_certified`,
`output_geometry_qualified`, and candidate publication/mutation gates false.
Pre-cancelled result and candidate calls must refuse before producing output;
source meshes must remain byte/field identical on every path. A later G7
release decision still requires sustained fuzzing, sanitizer runs, low-resource
measurements, and a separately reviewed responsiveness contract.

