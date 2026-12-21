# General Boolean classification interval audit

The disposable result now exposes a deterministic, operation-aware diagnostic
audit for its classification witnesses. The audit combines the recorded
classification bound with an outward-rounded finite coordinate scale, the
number of fragment decisions, and an operation multiplier. Ordered difference
uses a multiplier of two because its retained left and reversed right branches
carry separate classification uncertainty; union and intersection use one.

The audit rejects non-finite decision/vertex witnesses, negative or non-finite
classification bounds, and outward-arithmetic overflow. It records a stable
digest, sorted reasons, and an interval that is safe for the bounded
engineering witness. `complete` describes the checks themselves; `certified`,
`publication_ready`, and `mutation_ready` remain false because robust predicate
and exact construction enclosures are still independent qualification gates.

Evidence: `crates/ezee-core/src/boolean_result.rs` and
`crates/ezee-core/tests/boolean_classification_interval_audit.rs`.
