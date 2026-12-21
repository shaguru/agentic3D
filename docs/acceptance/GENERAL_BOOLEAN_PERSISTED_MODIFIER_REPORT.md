# Persisted generalized Boolean modifier contract

## Scope

`GeneralBooleanModifierRecord` provides a versioned, serializable definition
for the future scene Boolean modifier. It records:

- modifier ID and display name;
- target and operand object references;
- union, intersection, or difference operation;
- sampled frame and target-local/world coordinate space;
- diagnostic-only or require-qualified-output evaluation policy; and
- viewport/render visibility flags.

The record contains no evaluated mesh, generated component IDs, history entry,
or transaction state. It can therefore be persisted without implying that a
Boolean result is safe to publish.

## Migration and validation

Schema version `1` is the current standalone modifier schema. Version `0`
(including a missing `schema_version`) migrates deterministically by accepting
the legacy `id`, `target`, `operand`, `op`, and `policy` aliases and filling
explicit defaults for name, frame, space, policy, and visibility. Conflicting
canonical and legacy values, future schema versions, unknown fields, zero IDs,
same-object references, invalid names, and non-finite/out-of-range frames are
refused before a record is returned.

## Evaluation boundary

`evaluation_status` is metadata-only. It does not resolve scene objects,
evaluate geometry, allocate IDs, publish a candidate, mutate a scene, or write
history. It reports `diagnostic_only: true`, `evaluation_available: false`,
`publication_available: false`, and `mutation_available: false`, with explicit
unavailable gates for scene dependency qualification, propagated error,
qualified output, and transactional Apply. World-space records additionally
report the not-yet-qualified transform gate.

## Focused evidence

`crates/ezee-core/tests/boolean_modifier_contract.rs` passes **5/5**:

1. current-schema canonical JSON round trip;
2. schema-zero legacy alias migration;
3. malformed and future-schema refusal;
4. explicit diagnostic-only evaluation status; and
5. unknown-field refusal.

The module and focused test are rustfmt-clean. Publication and mutation gates
remain false.

