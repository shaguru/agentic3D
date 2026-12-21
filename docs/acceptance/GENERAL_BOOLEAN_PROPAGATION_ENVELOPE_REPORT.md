# General Boolean propagation envelope

The diagnostic propagation envelope joins the independently checked
classification, construction, stitching, volume, and represented-output
witness intervals into one deterministic aggregate interval. It validates
finite, nonnegative, ordered inputs and uses checked outward accumulation so
rounded overflow is refused rather than represented as an unbounded result.

The envelope records sorted missing proof obligations for robust predicate
enclosure, exact construction roots, and represented-output proof. It is a
review and agent-inspection artifact: `certified`, `publication_ready`, and
`mutation_ready` remain hard-false even when every bounded engineering check
is complete.

Evidence: `crates/ezee-core/src/boolean_propagation_envelope.rs` and
`crates/ezee-core/tests/boolean_propagation_envelope.rs`.
