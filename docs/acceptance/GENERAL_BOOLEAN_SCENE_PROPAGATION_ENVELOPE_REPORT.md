# General Boolean scene propagation-envelope report

The propagation envelope is now exercised at the Scene Apply boundary without
opening an Apply path. Its stable digest is used as the matrix identity and the
candidate/output audit identity for a diagnostic scene preview. The bridge
therefore refuses stale evidence and stale scene guards before any simulation.

The audit checks sorted unavailable gates, deterministic revalidation, evidence
digest drift, scene guard drift, and hard-false certification, publication, and
mutation state. It does not claim that the envelope is an independent proof;
robust predicate and exact construction enclosures remain open.

Evidence: `crates/ezee-core/tests/boolean_scene_propagation_envelope.rs`.
