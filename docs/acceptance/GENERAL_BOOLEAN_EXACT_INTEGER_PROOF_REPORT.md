# General Boolean bounded exact-integer proof scope

The test-only exact-integer boundary uses reduced i128 rationals for integer
fixtures. It cross-checks adaptive `robust::orient3d` signs and computes an
edge-plane root independently as an exact rational. The existing intersection
ledger is also inspected to ensure every construction interval is finite,
ordered, and contains its scalar event error.

This is a bounded fixture proof only. It does not enclose arbitrary persisted
f32/f64 coordinates, division roundoff, ray classification, topology, or
set-membership error. The general `propagated_error_certified`, publication,
modifier, Apply, and mutation gates remain false.

Evidence: `crates/ezee-core/tests/boolean_exact_integer_proof.rs`.
