# Component deletion contract

EZEE stores polygon faces and derives edges from their loops. Deleting a face
removes that face; deleting an edge removes every face incident to that edge;
deleting a vertex removes every face incident to that vertex. The operation
never silently dissolves a boundary or invents a replacement face.

The Rust commands are `mesh.delete_faces`, `mesh.delete_edges`, and
`mesh.delete_vertices`. Each validates the complete candidate before replacing
the source. The result includes:

- `removed_faces`: face IDs retired by the operation;
- `removed_edges`: canonical endpoint references no longer present after cleanup;
- `removed_vertices`: vertices removed by the operation and unused-vertex cleanup.

Unused vertices and UV0 entries for retired faces are removed. Surviving
vertices, faces, component IDs, and UV corners keep their values. Removing the
final face is valid and leaves an empty mesh object. Empty targets, duplicate
deletion targets, and stale component IDs are rejected. A deletion that leaves
two surface fans touching at one vertex is rejected as non-manifold.

## Merge by distance

`mesh.merge_vertices` is the first weld/merge-by-distance slice. Supply at
least two explicit source vertex IDs and a positive distance in meters. Every
connected group of selected vertices within that threshold keeps its lowest
stable component ID; the other IDs retire and the retained vertex keeps its
original position. Face loops are remapped, consecutive duplicate corners are
collapsed, and faces that lose three unique corners are removed. A remap that
would leave a self-overlapping or non-manifold result rejects atomically. A
non-planar surviving polygon is triangulated with fresh face IDs, preserving
material slots and UV corner correspondence. The result reports
`selected_vertices`, `removed_vertices`, `removed_faces`, `removed_edges`, and
any `face_remap` entries. Shape-key objects reject the topology edit so target
vertex IDs remain stable.

Python exposes `app.merge_vertices(object_id, vertex_ids, distance)` and
`ObjectHandle.merge_vertices(...)`; the generated command surface is
`app.commands.mesh_merge_vertices(...)`. The same command runs through CLI
scripts, JSON-RPC, and MCP `ezee_execute`. It is one undoable transaction,
supports dry-run and revision guards, and keeps the retained representatives
selected for the next operation.

Shape-key objects reject topology deletion because their target vertex IDs must
remain stable. A modifier stack is evaluated on both viewport and render
targets before the edit commits; an evaluation failure leaves geometry,
selection, revision, history, and allocation watermarks unchanged. Mute/remove a
modifier that requires closed geometry before deleting faces to open the mesh.

Delete is one undo step and supports dry-run, expected-revision guards,
save/reopen, Python, CLI command scripts, JSON-RPC, and MCP. Component selections
are cleared after successful deletion, with the mesh object remaining active.
Explicit API deletion commands take IDs and do not depend on UI selection.

Human controls use the active component mode:

| Mode | Max | Blender (edit mode) | Maya | Delete result |
|---|---|---|---|---|
| Vertex | `1` | `1` | `F9` | Remove incident faces |
| Edge | `2` | `2` | `F10` | Remove incident faces |
| Face | `4` | `3` | `F11` | Remove selected faces |

Shift-click adds or removes visible components. Vertex picking uses the source
cage and rejects occluded or hidden points. **Delete object** in Properties
always deletes the whole object. To retain the surrounding surface, use
[Dissolve](MODELING_DISSOLVE.md). [Bridge](MODELING_BRIDGE.md) joins boundary loops.
Component Move/Rotate/Scale is described in [component transforms](MODELING_TRANSFORMS.md). 

Schema 8 persists vertex selection; older schemas add an empty vertex selection
on open. Schema 9 added Bevel masks, schema 10 added Array/Solidify, schema 11
added Subdivision, and schema 12 added Weighted Normal/corner normals; saving
writes the current schema 19.
Tests in `crates/ezee-core/tests/components.rs`
cover cleanup, preserved UVs/IDs, non-manifold rejection, stale targets,
dry-run/history, save/reopen, shape keys, render-only modifiers, and migration.
