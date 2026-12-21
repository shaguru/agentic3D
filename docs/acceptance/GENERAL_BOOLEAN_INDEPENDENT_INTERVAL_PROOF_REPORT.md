# General Boolean independent interval proof cross-check

This test-only audit recomputes the propagation upper bound from raw result and
represented-output witnesses without calling the production envelope's
aggregation helper. It independently derives coordinate/decision scale,
operation multipliers, construction, stitching, volume, and output feature
terms, then checks that the reported envelope contains that recomputed bound.

The audit also checks deterministic digest replay, monotonic growth when the
construction interval expands, all three Boolean operation paths, sorted and
deduplicated missing-proof reasons, and hard-false certification/publication/
mutation state. It is an independent engineering cross-check; it does not
claim that robust predicates or exact construction roots are formally enclosed.

Evidence: `crates/ezee-core/tests/boolean_independent_interval_proof.rs`.
