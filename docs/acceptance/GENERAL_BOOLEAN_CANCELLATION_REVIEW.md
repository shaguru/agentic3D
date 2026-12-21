# General Boolean cancellation review

## Scope

This review covers the cooperative cancellation contract for the bounded G3
generalized Boolean pipeline: source extraction and pair ledgers, source-solid
qualification, guarded intersection events, constrained fragment triangulation,
the f64 result, represented-output audits, and disposable binary32 mesh
candidates.

This review supersedes the phase-only cancellation descriptions in the earlier
output review and kernel reports. Those frozen reports remain evidence for the
versions they reviewed. The current source/solid and G0/G1/G2 contracts are
recorded in [the source cancellation report](GENERAL_BOOLEAN_SOURCE_CANCELLATION_REPORT.md)
and [the cancellation oracle report](GENERAL_BOOLEAN_CANCELLATION_ORACLE_REPORT.md).

The public contract is deliberately bounded. Each cancellation-aware entry
point checks its `AtomicBool` before work and at owned loop boundaries, then
returns an error without publishing a partial record when cancellation is
observed. Calls into third-party or existing library routines are indivisible
until they return; the contract therefore does not promise a wall-clock
latency, a millisecond deadline, or process RSS control. Weighted geometry-byte
limits remain deterministic accounting, not allocator or peak-memory
measurements.

The decision is made when a checkpoint loads the token. A store racing after
the final successful load can coincide with a successful return. Consumers
that require cancellation to win a later scene commit need a separate commit
boundary; this disposable kernel does not publish scene state.

## Required invariants

- [x] Every public cancellation-aware entry point refuses a pre-cancelled token.
- [x] A false token produces byte-identical serialized output to the
      cancellation-free wrapper, under the same inputs and limits.
- [x] Source meshes, component-ID watermarks, UVs, normals, and caller-owned
      result records remain unchanged on refusal and success.
- [x] Cancellation is checked before result/candidate publication and after
      nested phases return.
- [x] Long sorting, cloning, hashing/serialization, pair scans, feature scans,
      and output-copy loops have cooperative checkpoints where ownership allows.
- [x] Mesh validation, UV checks, and half-edge construction receive the token
      through their internal cooperative wrappers. Individual robust predicates
      and Spade CDT calls remain indivisible library boundaries.
- [x] No review claim upgrades `output_geometry_qualified` or
      `propagated_error_certified`; those remain false until their separate
      numerical evidence exists.

## Public test matrix

`crates/ezee-core/tests/boolean_cancellation_review.rs` exercises pre-cancel
refusal and false-token byte equality across the exposed source, solid,
intersection, fragment, result, output, and mesh-candidate entries. It also
checks source evidence bytes before and after every group of calls. These tests
are deterministic and do not use sleeps, thread races, or elapsed-time
thresholds.

| Public entry, with `_with_cancellation` suffix | Pre-cancel refusal | False-token byte equality |
| --- | --- | --- |
| `general_boolean_ledger` | Covered | Covered |
| `general_boolean_source_audit` | Both policies, both operands | Both policies |
| `general_boolean_solid_qualification` | Both operands | Covered |
| `general_boolean_intersection_ledger` | Covered | Transverse-event fixture |
| `general_boolean_fragment_ledger` | Covered | Transverse-event fixture |
| `general_boolean_result` | Union/intersection/difference | Union/intersection/difference |
| `general_boolean_output_budget` | Covered | Covered |
| `general_boolean_output_graph_audit` | Covered | Covered |
| `general_boolean_output_audit` | Covered | Covered |
| `general_boolean_mesh_candidate` | Union/intersection/difference | Union/intersection/difference |

The tetrahedron sources carry UVs, material slots, corner normals, and explicit
component-ID watermarks. Snapshots include these populated attributes. Byte
equality compares the current plain wrapper with its cancellation-aware
counterpart; it is not a stored historical golden-file comparison.

Private module tests use the internal deterministic checkpoint hook to
cover cancellation during extraction, pair loops, digest writes, ray scans,
fragment construction, output feature loops, candidate copying, and final
publication checks. Integration tests cannot access that private hook and must
not simulate mid-work cancellation with timing.

The cancellation module now also provides an opt-in crate-private
`CheckpointBudget` for deterministic owned-work caps. It counts checkpoint
slices, preserves token-cancellation precedence, and emits a stable exhaustion
diagnostic; it is a work-unit bound rather than a wall-clock, allocator, or RSS
guarantee. The module also records test-only checkpoint metrics in
thread-local counters. The focused unit suite verifies that a successful
streaming digest visits the same number of checkpoints on repeated runs and
that per-stage counts sum to the total without leaking counts between stage
labels. The instrumentation is compiled out of production builds, so it adds
no production synchronization or callback cost. This is deterministic evidence
that checkpoint placement is exercised consistently; it does not establish a
wall-clock cancellation bound, allocator bound, or RSS guarantee.

The mesh-candidate tests verify the exact number of source qualification and
validation checkpoints in a successful upstream control, then skip those
checks before cancelling inside the rounded candidate's own solid and mesh
validation. This distinguishes a refusal during initial source rebuilding from
a refusal after a disposable candidate and its new local IDs exist.

## Audit notes and open work

An initial audit found that plain `Mesh::validate` could spend substantial work
in polygon geometry checks and vertex-fan traversal before returning to the
Boolean stage. The integrated implementation now threads the same token into
private validation, UV, normal, half-edge, and fan loops. This is meaningful
progress over before/after phase checks; final tests still need to exercise
these nested paths with the deterministic hook.

- [x] Keep the cancellation token threaded through source extraction, global
      pair classification, solid shell containment, event construction, and
      fragment triangulation.
- [x] Keep streaming digest checkpoints around `serde_json` writes so hashing
      does not create an unbounded cancellation blind spot.
- [x] Recheck every caller after API changes; a nested cancellation-aware call
      must receive the same token and a final pre-publication check.
- [x] Add private tests for cancellation at each expensive boundary and for
      unchanged source allocators after cancelled candidate construction.
- [x] Run focused integration tests, formatting, and strict targeted Clippy
      after all three production lanes have frozen signatures.
- [x] Keep allocator allocation, vector growth, object destruction, individual
      robust predicates, and individual Spade calls outside any wall-clock
      latency guarantee. Returning a cancellation error still drops disposable
      data and may perform substantial deallocation work.
- [x] Keep test-only checkpoint metrics deterministic and stage-scoped while
      preserving the cooperative-only latency and resource boundary.

## Evidence record

Frozen integrated evidence (artifact
`artifacts/validation-boolean-cancellation-20261104.json`) records **90 private
library tests, 2 public analytic cancellation oracles, and 5 public review
tests**, with 10 public token-aware entries. Workspace formatting, locked offline
workspace check, and all-target Clippy with `-D warnings` passed. The populated
UV/material/corner-normal fixtures remain covered by the 5 public review tests.

The artifact explicitly leaves `responsive_cancellation_qualified` and all
geometry/public Boolean gates false. Cancellation is therefore reviewed as a
cooperative checkpoint contract, not as a completed arbitrary-mesh CSG or
millisecond responsiveness qualification.

The latest focused run (`cargo test -p ezee-core --lib
boolean_cancellation::tests --locked --offline -j 1`) passed all **6** tests,
including deterministic total and per-stage checkpoint assertions plus the
owned checkpoint-budget cap and cancellation-precedence checks. `cargo fmt
--all` also passed. The integrated workspace authority is
`artifacts/validation-boolean-transitive-apply-output-20261106.json`.

