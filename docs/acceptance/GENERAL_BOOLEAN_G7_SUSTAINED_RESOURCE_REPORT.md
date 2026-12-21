# Generalized Boolean G7 repeated bounded-resource report

## Scope

`boolean_g7_sustained_resource.rs` is a deterministic follow-on campaign for
the existing fixed-seed G7 smoke campaign. It repeats 24 bounded tetrahedron
cases across three rounds, varies all three diagnostic operations and four
finite scales, and checks that each outcome is replay-stable. Successful
diagnostic results are serialized and decoded again; refused cases retain a
stable error string. Every run fingerprints both source meshes before and
after evaluation.

The campaign also exercises five independently restrictive result budgets:
weighted geometry bytes, output vertices, output triangles, topology tests,
and sampled triangle tests. Each restriction must refuse deterministically and
leave source fields unchanged. A pre-cancelled public result is retried for all
three operations before an uncancelled diagnostic retry, proving cancellation
precedence without opening publication or mutation.

## Explicit bounds

- 3 rounds × 8 cases = 24 bounded cases.
- Maximum serialized diagnostic result: 128 KiB.
- Maximum weighted result geometry: 8 MiB.
- Per-result work caps: 16,384 fragment classifications and output vertices or
  triangles; 65,536 sample, ray, or topology tests; and 4,096 containment
  tests.

These are configured counters and serialized-output limits. They do not claim
wall-clock latency, peak RSS, allocator behavior, sanitizer coverage, or
coverage-guided fuzzing qualification. A sustained production campaign still
needs process-level resource measurements and separately reviewed
responsiveness criteria.

## Acceptance boundary

The four focused tests require no panic, deterministic replay, source
immutability, and bounded counters on every accepted result. Results must be
complete and have propagated-error checking enabled, while
`output_geometry_qualified` remains false. Restrictive budgets and
pre-cancelled calls must refuse before producing output. Publication and scene
mutation remain unavailable.
