# General Boolean source and solid cancellation report

## Scope

This milestone adds cooperative cancellation to the bounded source-only Boolean
qualification paths. It covers source extraction, source self-intersection
audits, shell construction, exact ray containment, shell nesting, and occupied
volume reporting. The ordinary APIs keep their existing signatures and result
bytes; they run the same implementation without a cancellation token.

## API contract

`general_boolean_ledger_with_cancellation`,
`general_boolean_source_audit_with_cancellation`, and
`general_boolean_solid_qualification_with_cancellation` accept a shared
`AtomicBool`. A set token returns `EzeeError::InvalidArgument` with a
stage-specific cancellation message. The functions build all records in local
state and check once before publication, so a cancelled call cannot return a
partial audit, shell list, or volume record. The input `Mesh` is never mutated.

The source extraction path uses the same deterministic ordering as the normal
path. Its serializable triangle digest is produced by the shared chunked JSON
digest helper, which checks the token between 4 KiB writes and preserves the
`serde_json::to_vec` byte stream.

## Checkpoint coverage

The token is checked at source preflight, mesh validation, references, vertices,
face and triangle records, UVs, bounds, volume accumulation, sorting chunks and
merge passes, audit pair loops, broad-phase sweep records, and ledger
publication. Solid qualification adds checks around shell edge grouping and
union-find roots, edge matching, shell volume terms, containment matrix
allocation, every ordered shell query, ray attempts and ray-triangle tests,
depth and parent selection, ancestor-chain validation, shell output conversion,
occupied-volume accumulation, and final publication.

## Determinism and limits

Cancellation does not alter geometric predicates, shell orientation rules,
resource limits, or serialized ordering. The sorter uses deterministic 64-item
chunks and a stable merge. Mesh validation also polls within its dynamic
topology, attribute, and geometric scans. Individual allocations and releases,
tree operations, exact predicates, serializer writes, and sorting within one
64-record chunk remain indivisible; this contract does not claim a hard
wall-clock interruption bound.

Private deterministic regressions cover cancellation during shell grouping,
volume measurement, containment and ray work, nesting, and output assembly.
The public cancellation review verifies pre-cancel refusal, false-token byte
identity, and input immutability for source and solid APIs.

