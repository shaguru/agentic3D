# Boolean union invariant contract

Status: **mesh-level disjoint-union groundwork**. The current core exposes
`boolean_mesh_summary`, `classify_boolean_operands`, `boolean_preflight`, and
`boolean_union_disjoint`. The union operation accepts separated closed solids,
retains both disconnected surfaces, remaps IDs deterministically, and
preserves source attributes. It intentionally rejects touching and overlapping
bounds until a real intersection/stitching kernel exists. The scene command
`mesh.boolean_union_disjoint` and generated CLI/Python/MCP registry surfaces
now cover the disjoint MVP; a native operation-panel slice is implemented and
synthetically tested, while real OS-input acceptance and generalized CSG remain
open.

The focused files `crates/ezee-core/tests/boolean_union.rs`,
`boolean_command.rs`, and `boolean_union_invariants.rs` record the mesh,
scene-transaction, and independent-oracle boundaries that the future
intersection kernel must extend.

## Disjoint union acceptance contract

- [x] Add a mesh-level disjoint union operation with deterministic checked ID
  remapping and explicit limitations.
- [x] Add a scene-level public union operation with an explicit command/version
  contract and transaction/history behavior.
- [x] For disjoint closed operands, preserve the sum of source vertex, edge,
  face, and triangulated counts and retain zero boundary edges.
- [x] Check every output edge has one or two uses, every two-use edge is
  oppositely wound, every vertex fan is connected, and every connected solid
  has positive outward signed volume.
- [x] Produce deterministic output bytes independent of operand storage order,
  while retaining collision-free stable IDs and a checked allocator watermark.
- [x] Preserve or explicitly document UV0, corner-normal, and material-slot
  lineage for every source face and generated intersection face.
- [x] Repeat the same checks with sparse IDs near `u64::MAX` and reversed vertex
  and face storage.
- [x] Reject touching, overlapping, nested, open, nonfinite, duplicate-ID, and
  invalid-reference operands atomically; no scene, history, journal, or
  allocator state may change.
- [ ] Add deterministic seeded/property and sustained fuzz runs after the
  kernel exists. The current fixed tests are preflight regression evidence only.

## Current evidence boundary

The active tests verify the mesh-level operation's deterministic closed-solid
output, positive volume, incidence and lineage, sparse-ID handling, allocator
overflow, scene transaction/history behavior, and atomic rejection of
unsupported/invalid pairs. The native panel has synthetic parity coverage;
real OS-input acceptance and generalized-Boolean behavior remain open. Boolean
intersection coverage and the broader sustained-fuzzing release gate remain
open.
