# General Boolean output-envelope audit

The disposable candidate boundary is covered by an isolated output-envelope
audit over union, intersection, and ordered difference. It verifies the
declared represented-output witnesses: f64 finiteness, topology and embedding,
binary32 finiteness and round trip, outward round-trip/separation/altitude
intervals, f32 topology, feature separation, provenance, and triangle
orientation intervals.

The audit also checks deterministic refusal for non-finite vertices, rounded
overflow, and restrictive feature budgets. Missing proof reasons are sorted and
explicit. The candidate remains diagnostic: `propagated_error_certified`,
`output_geometry_qualified`, publication, and mutation remain false.

Evidence: `crates/ezee-core/tests/boolean_output_envelope_audit.rs`.
