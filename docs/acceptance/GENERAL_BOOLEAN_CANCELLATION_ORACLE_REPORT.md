# General Boolean cancellation oracle report

This report records the cooperative cancellation coverage for the bounded G0/G1/G2 Boolean diagnostics. The cancellation-aware entry points rebuild all source data from the caller's immutable meshes, poll a shared `AtomicBool` at bounded work intervals, and return an error without publishing a partial ledger. The existing entry points remain wrappers with no token and retain their serialized output contract.

## Public entry points

- `general_boolean_intersection_ledger_with_cancellation`
- `general_boolean_fragment_ledger_with_cancellation`

Both APIs take the token as the final argument. A token set before entry is rejected before limits, malformed-source checks, or geometry work. A false token follows the same code path as the legacy wrapper and is checked for byte equality in the private module tests and the cancellation review suite.

Implementation and witnesses:

- [Intersection/event implementation and deterministic private tests](../../crates/ezee-core/src/boolean_intersection.rs)
- [Fragment implementation and deterministic private tests](../../crates/ezee-core/src/boolean_fragments.rs)
- [Public analytic cancellation oracles](../../crates/ezee-core/tests/boolean_cancellation_oracles.rs)
- [Independent public cancellation review](../../crates/ezee-core/tests/boolean_cancellation_review.rs)

## Checkpoint coverage

### Intersection/event ledger

- source-ledger completion and source digest streaming
- pair validation and transverse-pair iteration
- three-corner sign, edge-cut, and endpoint deduplication loops
- endpoint proximity checks and exact-support resolution
- event insertion and existing-event proximity checks
- final publication checkpoint

The private deterministic unit oracle selects each stage through the test-only checkpoint hook. It verifies cancellation errors contain the selected stage, the token is set, and both input meshes serialize to their pre-call bytes after every refusal.

### Fragment/PSLG ledger

- source and event digest serialization (4 KiB writer chunks)
- incidence/event-set construction
- event vertex collection and source-boundary splitting
- split-point ordering through the shared cancellable sorter
- constraint uniqueness, pair crossing, graph-degree, and coverage checks
- CDT vertex/constraint ordering and insertion
- CDT output ordering
- fragment incidence, edge/constraint retention, and crossing checks
- final publication checkpoint

The private deterministic unit oracle exercises these checkpoints with stage-specific cancellation and verifies immutable source bytes and the false-token serialized retry. The existing 720-node-order and 720-constraint-order permutation tests remain regression coverage through the unchanged no-token `Budget::new` constructor.

## Cooperative limits

The token is checked between each variable-size loop item, before each Spade vertex or constraint operation, between at most 64-item sort chunks and individual merge/copy items, and between at most 4 KiB digest-writer chunks. Fixed-size arithmetic and triangle-corner loops remain small. One external Spade operation, one BTree operation, memory allocation, or destruction of disposable scratch state can finish before the next token check. These are cooperative checkpoints, not an interruptible allocator or a hard latency guarantee.

## Determinism and publication rules

- Cancellation returns `EzeeError::InvalidArgument`; no partial event or fragment ledger is returned.
- Source meshes are never mutated. The tests compare serialized source bytes before and after every cancellation refusal.
- Digest checkpoints stream exactly the same serde JSON bytes as the legacy `serde_json::to_vec` path, so uncancelled digests remain byte-identical.
- Accounting remains deterministic checked work (`vertices`, `constraints`, `fragments`, planar tests, and geometry bytes). It is not a process RSS or wall-clock guarantee.

## Validation status

- `cargo check -p ezee-core` passes after the cancellation changes.
- `cargo test -p ezee-core --lib boolean_intersection::tests::cancellation` passes both focused intersection cancellation tests.
- Fragment and public integration suites are ready for the central integrated verification run.
- Full G3 classification/output certification remains outside this report and is intentionally not claimed by these G0/G1/G2 oracles.
