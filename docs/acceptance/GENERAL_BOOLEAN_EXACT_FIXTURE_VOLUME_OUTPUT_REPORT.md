# General Boolean exact fixture volume and output cross-check

This fixture-scoped audit promotes the actual persisted cube coordinates to
integer numerators at denominator two and computes signed volumes with `i128`
determinants.  The independent oracle confirms volumes 64 and 1 for the outer
and inner cubes, then checks union, intersection, and ordered difference
identities of 64, 1, and 63 against the diagnostic result.

The audit also checks independent triangulated closed-edge incidence, repeated
candidate/result/output-audit digests, and the declared f64/f32 feature
witnesses.  It remains bounded evidence for exact stored fixture coordinates;
it is not a proof for arbitrary floating-point CSG inputs.  Certification,
publication, modifier execution, Apply, and mutation remain false.

Evidence: `crates/ezee-core/tests/boolean_exact_fixture_volume_output.rs`.
