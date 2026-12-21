# Generalized Boolean qualification matrix

## Scope

This slice joins the existing qualification boundaries into one deterministic
matrix. It exercises predicate/contact classification, construction-event
intervals, result propagation, represented f64/f32 output auditing, and the
read-only Apply plan using the same finite tetrahedron and cube fixtures.

## Evidence

`crates/ezee-core/tests/boolean_qualification_matrix.rs` covers:

- disjoint, transverse, coplanar-overlap, tangent, and repeated event-ledger
  classifications;
- finite, ordered construction-error intervals for every event endpoint;
- union, intersection, and difference result propagation;
- f64/f32 output-audit completion and finite interval witnesses;
- candidate and Apply-plan identities with all publication gates closed;
- clean source-audit evidence and deterministic non-finite-source refusal for
  every operation.

The test also checks that source bytes remain unchanged through the full
result/output/Apply diagnostic path.

## Boundary decision

The matrix demonstrates complete bounded diagnostics for the declared fixtures,
but it does not certify arbitrary CSG predicates, construction error, or ideal
output geometry. `propagated_error_certified`, `output_geometry_qualified`, and
`can_apply` remain false by construction. A future publication decision still
requires the broader numerical/contact matrix, sustained fuzzing, hard
resource/cancellation measurements, and a transactional scene implementation.
