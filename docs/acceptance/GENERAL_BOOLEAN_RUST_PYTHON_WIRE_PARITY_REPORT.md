# General Boolean Rust/Python wire parity

Date: 2026-11-07

## Scope

The Rust `GeneralBooleanPropagationEnvelope` is the producer of the diagnostic
envelope consumed by Python and MCP agents. Its version-1 JSON uses six fixed
two-element arrays (`classification_interval`, `construction_interval`,
`stitching_interval`, `volume_interval`, `output_interval`, and
`aggregate_interval`) and calls the remaining proof list
`missing_proof_reasons`. It does not serialize the Python-only `checks` or
`missing_proofs` fields.

The Python contract now accepts the actual Rust shape and retains every Rust
witness in its canonical envelope. It also continues to accept the earlier
Python fixture shape as a deliberately separate legacy format. The formats
cannot be mixed, and the contract still requires finite ordered intervals,
aggregate containment, sorted proof reasons, a lowercase hexadecimal digest,
and hard-false certification/publication/mutation flags.

## Evidence

- `crates/ezee-core/tests/boolean_wire_parity.rs` serializes the production
  result/output/envelope path for union, intersection, and difference, checks
  round-trip deserialization, and compares the serialized payload to
  `python/tests/fixtures/propagation_envelope_rust_v1.json`.
- `python/tests/test_propagation_envelope_cross_surface.py` validates that
  frozen Rust output through the direct Python contract and MCP dispatch is
  identical, and exercises malformed interval, aggregate, proof-list, digest,
  and publishable-flag rejection.
- `python/ezee/propagation_contract.py` contains the explicit dual-format
  parser and schemas. The Rust format is metadata-only; `complete` does not
  imply certification because the open proof reasons remain unavailable.

## Gate status

This work proves serialization and consumer parity only. It does not certify
general Boolean predicate, construction-root, topology, represented-output, or
transactional Apply correctness. All certification, publication, and mutation
gates remain false.
