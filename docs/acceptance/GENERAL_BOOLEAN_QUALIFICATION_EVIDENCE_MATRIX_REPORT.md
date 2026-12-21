# General Boolean Qualification Evidence Matrix

Status: diagnostic evidence only. Publication and scene mutation remain disabled.

The qualification report already exposes a compact set of gates. The evidence
matrix records the checks behind those gates so a human or agent can inspect
why a candidate is complete, qualified, or still blocked:

- **Predicate** checks source-audit completion, complete unordered pair
  coverage, finite triangle records, source operand binding, self-intersection
  findings, and the result's shell-containment qualification.
- **Construction** checks result completeness, closed topology, shell
  containment, propagated witness checks, finite/non-negative error witnesses,
  vertex and triangle references, shell references, and source-solid evidence.
- **Contact** checks candidate/pair cardinality, event-count consistency,
  triangle-index bounds, deterministic class coverage, and ambiguous-contact
  refusal.
- **Output** checks the represented f64/f32 audit, rounded vertex cardinality,
  all finite/topology/feature/provenance/orientation interval flags, and finite
  output witnesses.

Each domain exposes both `complete` and `qualified`. A diagnostic pass can be
complete while `qualified` is false: exact propagated construction intervals,
represented-output qualification, and the eventual scene transaction remain
explicit open gates. The matrix digest is computed from canonical JSON with
sorted failure reasons, making repeated reports replayable.

Implementation:

- `crates/ezee-core/src/boolean_qualification_evidence.rs`
- `crates/ezee-core/tests/boolean_qualification_evidence.rs`

The module is intentionally separate from the compact report so the public
export can be reviewed and integrated independently. The test fixture expects
the parent crate to export the module from `lib.rs`.

Validation target: two focused Rust tests (`matrix_is_stable_and_explains_open_gates`,
`matrix_refuses_non_finite_result_evidence`).
