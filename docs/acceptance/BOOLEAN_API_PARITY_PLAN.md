# Boolean API and cross-surface parity plan

**Status:** disjoint union and bounded axis-aligned box union/intersection/
difference slices implemented; cross-surface and native acceptance checklist
remains active. The current release contains conservative mesh-level Boolean
operations plus transactional scene commands. This document defines the
remaining contract before the slice can be advertised as complete generalized
CSG.

**Scope:** two-operand solid Boolean operations, beginning with an explicitly
named disjoint union and a bounded exact box kernel. `mesh.boolean_boxes` is a
version-1 capability for eight-corner, six-quad axis-aligned boxes; arbitrary
polygon CSG and rotated inputs remain separate future evidence.

## Bounded box slice — 2026-11-04

`boolean_axis_aligned_boxes` implements `union`, `intersection`, and ordered
`difference` using an exact source-plane cell arrangement. The scene command
`mesh.boolean_boxes` keeps the target, removes the operand, and shares the
same dry-run, rollback, history, save/reopen, command-log, Python, CLI, MCP,
and native `ui_busy` guards as the older command. Every output face carries
operand/source-face/reversal provenance; UV0 is interpolated, material slots
are copied, and corner normals are cleared explicitly. Four command tests,
release-backed Python/CLI/MCP tests, and five native-focused panel/bridge tests
pass. See [box kernel report](BOOLEAN_BOX_KERNEL_REPORT.md).

## 1. Baseline: what exists today

The editable mesh API in `crates/ezee-core/src/boolean.rs` currently exposes:

- `boolean_mesh_summary(&Mesh)` and `Mesh::boolean_preflight`;
- `classify_boolean_operands(&Mesh, &Mesh)` and its `Mesh` convenience method;
- `boolean_preflight(&Mesh, &Mesh)`;
- `boolean_union_disjoint(&Mesh, &Mesh)` and `Mesh::boolean_union_disjoint`.

The implementation validates renderable finite meshes, closed manifold
topology, non-zero bounds, positive outward signed volume, and a deterministic
scale-derived tolerance. A pair is classified as `disjoint`, `touching`, or
`overlapping`. Only bounds separated by more than the tolerance pass the
preflight. The disjoint operation concatenates two closed surfaces, preserves
source attributes, remaps the right operand's component IDs from the left
allocator, and validates a disposable result before returning it.

This is a disconnected-surface union, not a general CSG operation. It does not
split faces, classify inside/outside fragments, stitch contours, weld
intersection vertices, or produce a single connected shell. The scene command
`mesh.boolean_union_disjoint` retains the target object, removes the operand,
requires identity transforms with matching material assignments, rejects
modifiers/shape keys/animation, and is undoable and journal-replayable. Object
transform baking and generalized intersection/stitching remain open. A native
operation-panel slice now exists with synthetic preview/apply/cancel tests;
real Windows input acceptance remains open.

The current stable failure text includes:

- `boolean preflight requires non-empty operands`;
- `boolean preflight requires closed manifold operands`;
- `boolean preflight requires finite non-zero bounds`;
- `boolean preflight requires a non-zero-volume closed solid`;
- `boolean preflight requires outward-oriented operands`;
- `boolean preflight rejects touching operands until the intersection kernel is implemented`;
- `boolean preflight rejects overlapping operands until the intersection kernel is implemented`;
- `boolean union component ID space exhausted`.

The independent tests in `crates/ezee-core/tests/boolean_preflight.rs`,
`boolean_union.rs`, `boolean_command.rs`, `boolean_union_invariants.rs`, and
`boolean_robustness.rs` are the current evidence boundary. The remaining
ignored contract records generalized parity beyond the disjoint command;
synthetic native panel and transport parity are recorded below. `docs/acceptance/NEXT_BOOLEAN_UNION_PLAN.md` and
`docs/acceptance/NEXT_BOOLEAN_FUZZ_PLAN.md` remain the governing kernel and
fuzzing plans.

## Three-agent integration evidence — 2026-11-01

- [x] Native panel lane: `crates/ezee-app/src/operation_panel.rs` now exposes
  explicit target and operand selectors for **Union (disjoint)**, disposable
  preview feedback, Apply/Reset/Cancel, and one-step undo/redo. Focused panel
  coverage passes 2/2; the full app suite passes 200/200 with 10 GPU tests
  ignored.
- [x] Accessibility lane: the same panel publishes stable AccessKit labels
  and polite/assertive feedback for missing and equal operands, and keyboard
  traversal reaches both selectors and all footer actions. See
  `docs/acceptance/BOOLEAN_UI_ACCESSIBILITY.md`.
- [x] API parity lane: `python/tests/test_boolean_api.py` compares typed sync
  and async Python, CLI, and MCP behavior for dry-run, commit, stale revision,
  malformed input, undo/redo, save/reopen, and the structured `ui_busy` error.
  The focused file passes 5/5 and the combined targeted API run passes 11/11.
- [x] Robustness lane: `crates/ezee-core/tests/boolean_robustness.rs` runs 64
  deterministic disjoint-union seeds plus malformed mesh/command-wire cases,
  semantic zero IDs, panic guards, deterministic serialization, failed scene
  atomicity, and normalized core/JSON-RPC comparison. It passes 5/5.

These checks close the first native/API/robustness integration slice for the
disjoint command. They do not close generalized CSG, sustained fuzzing,
sanitizer, or real Windows OS-input acceptance.

## 2. Contract decisions before implementation

- [x] Give the first command an honest name: `mesh.boolean_union_disjoint` (or
      another name containing `disjoint`). Do not expose it as `boolean.union`
      while it only concatenates separated shells.
- [ ] Reserve the general operation field for a later versioned command with
      `union`, `intersection`, and `difference`. Operand order is significant
      for `difference` and must be visible in every client.
- [ ] Require two distinct source object IDs. The target is the left operand;
      the tool is the right operand. Missing, deleted, or equal IDs fail before
      any allocator, selection, history, or journal mutation.
- [ ] Define transform policy explicitly. MVP accepts identity object
      transforms only, or explicitly bakes both transforms into a disposable
      operand candidate. Never silently compare local-space bounds as if they
      were world-space bounds.
- [ ] Define evaluation policy explicitly. MVP rejects unapplied topology-
      changing modifiers, shape keys, and animated topology inputs. A later
      command may accept `bake_evaluated` with a frame/evaluation target and a
      report of what was baked.
- [ ] Choose object lifecycle before exposing the command. Recommended MVP:
      replace the left object with the result, remove the right tool object,
      preserve the left object ID/name, and report both IDs. A future
      `keep_tool` or `create_new` option needs its own selection, material,
      animation, and undo contract.
- [ ] Define disjoint output as two disconnected closed components. Do not
      claim analytic CSG union semantics until overlapping, touching, nested,
      and crossing shells have an implemented intersection kernel.
- [ ] Keep tolerance optional and bounded. If supplied, it must be finite,
      positive, within a documented range, and included in the result and
      journal. The default must be derived from geometric scale, not component
      IDs or storage order.
- [ ] Define attribute lineage. Source UV0, corner normals, face material slots,
      and component provenance are copied for disjoint source faces. Generated
      cut faces in a future CSG milestone need a separate policy; never claim
      seamless UVs or normal continuity without evidence.
- [ ] Define empty-result behavior for future intersection/difference as a
      typed result or typed empty object. Do not encode it as an accidental
      deletion.

## 3. Proposed typed command and result

The command must be added through the single `define_commands!` declaration in
`crates/ezee-core/src/command.rs`, so Serde, JSON Schema, descriptors, and
discovery are generated from one source.

### Disjoint MVP command

```json
{
  "command": "mesh.boolean_union_disjoint",
  "args": {
    "target_object_id": 12,
    "operand_object_id": 13
  }
}
```

The typed fields are:

- `target_object_id`: left/source object retained by the result;
- `operand_object_id`: right/tool object consumed by the MVP lifecycle;
- no implicit selection-derived operands;
- no unbounded epsilon or hidden frame argument.

The result must carry enough information for every client to render the same
outcome without another mutation:

```json
{
  "result": "BooleanUnionApplied",
  "data": {
    "target_object_id": 12,
    "removed_object_id": 13,
    "operation": "union_disjoint",
    "components": 2,
    "vertices": 16,
    "edges": 24,
    "faces": 12,
    "triangles": 24,
    "boundary_edges": 0,
    "tolerance": 0.000002,
    "signed_volumes": [1.0, 1.0],
    "provenance": "source_faces_preserved"
  }
}
```

Exact field names may follow existing Rust conventions, but the semantic
fields above are required. `removed_object_id` is present even if a later
profile keeps the tool; lifecycle options must be reflected in the result
rather than inferred from the command name. The result is undoable and is
included in `changed_ids` for both affected objects.

### Future general command

After a real intersection kernel exists, add a separately reviewed command such
as `mesh.boolean`:

```json
{
  "command": "mesh.boolean",
  "args": {
    "target_object_id": 12,
    "operand_object_id": 13,
    "operation": "difference",
    "tolerance": null,
    "keep_tool": false,
    "evaluation_target": "base"
  }
}
```

Its version must change when contact policy, topology/attribute semantics, or
object lifecycle changes. A client must be able to discover whether a command
supports disjoint-only behavior or full CSG before sending it.

## 4. Registry, project schema, and compatibility

- [x] Add the command descriptor with category `modeling`, a precise summary,
      context restrictions, result name, and a link to this plan or the
      implementation contract.
- [x] Generate and test command input, command, and result schemas from the
      typed declarations. Reject unknown fields consistently at the wire.
- [x] Make `registry.discover` report the capability, version, mutation flag,
      revision requirement, dry-run support, undoability, execution method,
      Python method, and standalone schemas.
- [ ] Do not increment the project schema merely for a non-persisted command.
      Increment the command registry version only when the public command
      descriptor/schema compatibility changes, and record the compatibility
      decision in the release notes.
- [ ] Increment project schema only if Boolean modifier/history/provenance
      data becomes persisted in project files. Add migration fixtures for every
      readable schema and verify old projects remain byte-stable until save.
- [ ] If a later Boolean modifier or operation history is persisted, version
      that representation independently and document how old clients fail or
      ignore it. Never deserialize a newer Boolean policy as an older one.
- [ ] Keep the registry counts and generated references updated in one atomic
      change; do not hand-edit generated Python or schema files.

## 5. JSON-RPC and CLI parity

- [x] Route all mutations through `command.execute`, with the existing
      `project_id` and `expected_revision` guard. A command without a fresh
      revision must fail before Boolean validation.
- [ ] Support `dry_run`: return predicted result, counts, tolerance, changed
      IDs, and digest/state-digest predictions while leaving revision, content,
      selection, allocator watermarks, history, journal, and files unchanged.
- [ ] Preserve structured errors and stable error classes. Transport envelopes
      may differ, but the normalized error code, message, operation, operands,
      and diagnostics must match the core contract.
- [x] Expose the command through CLI discovery and `run`/`command.execute`.
      CLI output must include JSON suitable for differential comparison; human
      output may be a view of the same result.
- [ ] Add command-registry discovery fixtures proving that a client can learn
      the disjoint-only limitation and required source fields without reading
      implementation code.
- [ ] Test stale project/revision, malformed JSON, unknown fields, missing
      operands, and duplicate/equal IDs. All failures must be atomic.

## 6. Python sync and async clients

- [x] Add a typed synchronous helper whose argument names mirror the wire
      fields, for example `boolean_union_disjoint(target_object_id,
      operand_object_id, *, expected_revision=None, dry_run=False)`.
- [x] Add the corresponding async helper with the same defaults, return shape,
      revision behavior, and exception mapping. Do not let async expose a
      different feature subset.
- [ ] Return the typed Boolean result plus project/revision/digest metadata;
      expose changed IDs and dry-run status without requiring raw transport
      parsing.
- [ ] Map `ui_busy`, `revision_conflict`, invalid source topology, unsupported
      relation, and allocator exhaustion to stable Python exceptions or error
      codes. Preserve the server's structured details for diagnostics.
- [ ] Add sync/async parity fixtures for success, dry-run, every rejection
      class, save/reopen, undo/redo, and command-log replay. The current
      `test_boolean_api.py` covers all listed cases except command-log replay.
- [x] Ensure generated API references and examples identify the command as
      disjoint groundwork rather than completed general CSG.

## 7. MCP parity

- [ ] Add the Boolean operation to the MCP tool schema with explicit source
      object IDs, operation/lifecycle fields, optional dry-run, and expected
      revision.
- [ ] Return `structuredContent` containing the normalized command result,
      revision, digest, state digest, changed IDs, tolerance, and diagnostics.
      Text content may summarize the result but must not be the only channel.
- [ ] Keep MCP validation identical to JSON-RPC/Python. Unknown fields,
      unsupported operations, and invalid numeric values must fail before any
      scene mutation.
- [ ] During a native draft, reads and dry-runs remain allowed; committed
      Boolean writes return `ui_busy`. An old optimistic write returns
      `revision_conflict` after a human commit.
- [ ] Add an MCP differential fixture that sends the same normalized request
      as core, CLI, and Python and compares result/error classes, changed IDs,
      final digest, state digest, and journal behavior.

## 8. Native human workflow and keymap profiles

- [x] Add a Boolean operation panel with explicit target/tool selectors, the
      operation label (`Union (disjoint)` for MVP), validation summary,
      tolerance/evaluation policy, and a clear unsupported-contact message.
- [x] Implement preview as a disposable candidate. Preview must not change
      revision, selection, history, journal, allocator watermarks, or saved
      files. Apply commits one undoable transaction; Cancel discards it.
- [ ] Disable Apply while source selection is incomplete, a source is missing,
      a dialog/draft guard is active, or the candidate fails strict validation.
      Show the same structured error code used by agents.
- [ ] Preserve the host application's familiar concepts: target/tool order,
      modifier/evaluated state, object selection, named result, and undo. Do not
      add profile-specific Boolean semantics.
- [ ] Add 3ds Max, Blender, and Maya hotkeys only after the semantic panel and
      command are stable. A keymap may invoke the same command, but a shortcut
      must never bypass source validation, revision guards, or journal capture.
- [ ] Record one native run per keymap profile if parity is claimed. The run
      must show read, dry-run, `ui_busy` during a pending draft,
      `revision_conflict` after a human commit, rediscovery, fresh commit,
      undo/redo, and journal replay.

## 9. Journal, replay, save, and undo contract

- [ ] Journal entries record the exact typed command, command/registry version,
      project schema, revision before/after, content digest before/after,
      state digest before/after, origin, and normalized result.
- [ ] A dry-run, preview, rejected command, or native Cancel adds no journal
      entry and consumes no component/object/modifier/shape-key IDs.
- [ ] A failed batch containing Boolean leaves scene bytes, digest, revision,
      undo/redo branches, selection, allocator watermarks, and journal exactly
      unchanged.
- [ ] Undo restores both operands and all object/selection/material/animation
      state. Redo reproduces the same output IDs, digest, state digest, and
      result payload.
- [ ] Save/reopen preserves the committed result and schema. Exported command
      logs replay against a clean scene and produce byte-identical canonical
      content and state digests.
- [ ] Verify allocator watermark behavior with sparse IDs and values near
      `u64::MAX`; exhaustion must fail atomically before changing either object.

## 10. Error contract

Every surface must normalize these conditions to a stable error class and
include operand IDs plus a useful diagnostic where available:

| Condition | Required behavior |
|---|---|
| Missing source object | `invalid_argument`; no mutation |
| Same target and tool ID | `invalid_argument`; no mutation |
| Empty mesh | `invalid_argument`; no mutation |
| Open or non-manifold mesh | `invalid_argument`; no mutation |
| Non-finite/zero-scale/zero-volume mesh | `invalid_argument`; no mutation |
| Inward winding | `invalid_argument`; no mutation |
| Touching/coplanar/tangent operands | stable `unsupported`/`invalid_argument` until contact policy exists |
| Overlapping or nested operands | stable unsupported error until intersection kernel exists |
| Non-identity transforms | stable unsupported error or explicit evaluated/bake path |
| Topology-changing modifiers | stable unsupported error or explicit bake path |
| Shape keys/animated topology | stable unsupported error; never silently mismatch targets |
| Invalid tolerance | `invalid_argument`; no mutation |
| Stale revision | `revision_conflict`; no mutation |
| Native draft/dialog guard | `ui_busy`; reads and dry-runs remain available |
| Component/object allocator exhaustion | stable exhaustion error; no mutation |

Error strings may be human-readable and evolve, but machine clients depend on
the code/category and structured fields. Tests should assert the code and
atomicity; exact prose is a compatibility decision only where existing tests
already make it part of the contract.

## 11. Verification matrix

### Kernel and scene tests

- [ ] Disjoint cubes with normal, reversed storage, sparse IDs, UV0, corner
      normals, material slots, and high allocator watermarks.
- [ ] Output vertex/edge/face/triangle counts equal the component sum; boundary
      count is zero; every edge has one or two uses and closed edges have
      opposite winding; vertex fans are connected; each component has positive
      signed volume.
- [ ] Reversed operand storage and repeated runs produce canonical byte-identical
      output where the contract permits commutation; IDs remain collision-free.
- [ ] Touching, overlapping, nested, open, nonfinite, invalid-reference,
      duplicate-ID, zero-volume, inward, equal-ID, and allocator-exhaustion
      fixtures reject atomically.
- [ ] Scene command tests verify target/tool lifecycle, selection, materials,
      hidden state, modifiers, shape keys, transforms, undo, redo, and digest.

### Protocol and agent tests

- [ ] Registry discovery contains complete input/output schemas and limitation
      metadata.
- [ ] JSON-RPC, CLI, Python sync, Python async, and MCP normalized fixtures
      agree on success/error class, result data, changed IDs, digest, and
      journal.
- [ ] Dry-run, stale revision, native `ui_busy`, and malformed input tests
      prove no state mutation.
- [ ] Save/reopen and command-log replay produce the same canonical digest and
      state digest.

### Native tests

- [ ] Operation panel preview/apply/cancel is visible and uses committed
      revision guards.
- [ ] The ordered human/agent parity run is captured with screenshots, visible
      error/status text, transcript, project files, and journal under one
      immutable artifact directory.
- [ ] 3ds Max, Blender, and Maya profiles invoke the same semantic command and
      have separate evidence if profile equivalence is claimed.

## 12. Staged implementation checklist

### Stage A — contract and mesh evidence

- [x] Keep the current mesh preflight and disjoint-union implementation
      conservative and explicitly documented.
- [ ] Record the command/result/lifecycle decisions above in a reviewed design
      note.
- [ ] Extend independent Boolean invariant tests and preserve fixed failing
      fixtures as regression inputs.

### Stage B — core scene command

- [ ] Add the typed command/result through the generated declaration.
- [ ] Implement a disposable candidate path with strict validation and checked
      ID remapping.
- [ ] Define target/tool replacement, selection, materials, and animation
      behavior; reject unsupported evaluated inputs atomically.
- [ ] Add scene tests for success, dry-run, failure atomicity, undo/redo, and
      watermarks.

### Stage C — discovery and protocol

- [ ] Add registry schemas and discovery metadata.
- [ ] Route JSON-RPC and CLI through guarded `command.execute`.
- [ ] Add normalized wire/error fixtures and update generated references.

### Stage D — SDK and MCP

- [ ] Add sync and async Python helpers with identical contracts.
- [ ] Add MCP input/output schema and `structuredContent`.
- [ ] Verify dry-run, `ui_busy`, `revision_conflict`, and journal behavior.

### Stage E — native editor

- [ ] Implement operation panel draft/preview/apply/cancel and committed-state
      guards.
- [ ] Add profile bindings only after semantic tests pass.
- [ ] Capture the ordered native human/agent acceptance run.

### Stage F — full CSG follow-up

- [ ] Implement robust intersection splitting/classification/stitching as a
      separately reviewed kernel milestone.
- [ ] Add union/intersection/difference fixture and volume identities,
      provenance, tolerance, contact, nested, and transform contracts.
- [ ] Add sustained deterministic/property/fuzz runs and minimized regressions.

## 13. Release gate and explicit limitations

The disjoint mesh/scene slice may be marked complete only when its normalized
core, CLI, Python, MCP, native, journal, and save/reopen evidence is attached.
It must still be labeled **disjoint union groundwork** if intersecting shells
are rejected.

Do not close `boolean_coverage`, `sustained_fuzzing`, or
`public_alpha_gates_complete` merely because the disjoint command passes. Keep
those gates open until overlapping, touching, nested, and crossing cases have a
real, independently tested intersection kernel and the sustained malformed-
input/fuzzing evidence required by `NEXT_BOOLEAN_FUZZ_PLAN.md`.

The MVP does not promise exact 3ds Max, Maya, or Blender Boolean behavior,
global self-intersection repair, arbitrary non-manifold input, seamless UV
generation, material blending, normal continuity across generated cuts,
topology-changing modifier animation, or silent shape-key remapping.

## Exit checklist

- [ ] Contract and lifecycle decisions reviewed and versioned.
- [ ] Mesh kernel passes independent invariants and atomic rejection tests.
- [ ] Scene command, registry, JSON-RPC, CLI, Python sync/async, MCP, and
      native panel expose matching schemas and result/error semantics.
- [ ] Dry-run, revision conflict, native busy guard, undo/redo, save/reopen,
      journal export, and replay are covered.
- [ ] Canonical fixtures, minimized malformed inputs, and sustained-run
      artifacts are reproducible from a clean checkout.
- [ ] Limitations are visible in discovery and user documentation.
- [ ] A named reviewer accepts the evidence; public-alpha gates remain open
      for any missing Boolean or fuzzing scope.
