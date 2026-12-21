# Generalized Boolean qualification report

## Scope

`GeneralBooleanQualificationReport` joins independently generated source
self-intersection audits, contact ledgers, result witnesses, represented-output
audits, and the read-only Apply plan. It records the operation, finite scale
class, stable evidence digests, observed contact classes, and one explicit
reasoned status for each publication gate.

The report rejects incomplete or mismatched evidence before construction. It
does not infer arbitrary CSG correctness from a clean fixture, and it never
changes the underlying result, output, candidate, scene, history, allocator,
or mutation flags.

## Gate boundary

The current report can show finite, complete diagnostic evidence while keeping
`propagated_error_certified`, `output_geometry_qualified`, publication, and
mutation false. Reasons are sorted and deduplicated before the report digest is
computed, so the same evidence produces the same serialized identity.

## Focused evidence

`crates/ezee-core/tests/boolean_qualification_report.rs` covers stable report
identity, contact-class capture, explicit closed gates, and deterministic
refusal of incomplete evidence. The parent lane exports the module from
`ezee-core` before running the focused Cargo test.
