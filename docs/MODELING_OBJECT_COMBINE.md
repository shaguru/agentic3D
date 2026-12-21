# Detach and attach objects

Detach makes a new object from selected source faces. Attach combines several
objects into one target. Both edits are atomic, use the same Rust commands as
Python and agents, and support undo/redo, native previews, and save/reopen.

![Attach preview with explicit evaluated baking](images/object-combine.png)

## Detach selected faces

In Face mode, select the faces to split and choose **Detach faces** from
Properties or F3. Give the new object a name. Enable **Copy selection** to keep
the original faces, or leave it off to move them. Preview the result, then
Apply. Cancel restores the committed scene without reserving IDs.

Boundary vertices are independently owned by each object after the split.
Vertex-touching patches receive additional independently owned vertices where
needed to keep each surface fan manifold. UVs,
corner normals, materials, object transforms, and compatible shape/transform
animation follow the faces. Existing source IDs remain scoped to each object;
additional fan vertices receive fresh IDs with reported split lineage.
The new object's faces become selected. Moving every source face removes the
empty source object; Copy retains it.

Modifier stacks are copied and validated on both resulting cages. If an active
mask no longer resolves or a modifier cannot operate on the split surface,
edit/mute/apply that modifier first. Invalid splits preserve the scene and
history. This command takes source face IDs, including when the viewport shows
an evaluated modifier result.

Bevel masks keep their explicit IDs. The first fan keeps the original vertex
ID; extra fan vertices are not automatically added to a mask. Scripts can use
`source_vertex_splits` and `detached_vertex_splits` to extend masks deliberately.
A split rejects if a fresh vertex would take over an ID already referenced by
a mask, including a generated or currently disabled reference. Edit or apply
that stack before detaching. General mask remapping through topology-changing
stacks remains separate work.

## Attach into a target

In Object mode, select the target and choose **Attach objects**. Choose the
source objects in the panel. Explicit hidden sources are included; the list
labels their visibility. The target retains its visibility policy. Attach
removes the chosen source objects and selects the target in one undo step.
Coincident vertices stay separate; use Weld afterward when that is intended.

Source mode preserves the target's editable setup. Source positions are placed
in target-local space, preserving their current world placement. Added parts
follow the target's later transforms. UVs, corner normals, and resolved face
materials retain their source appearance. New components receive fresh target
IDs; results report per-object vertex/face remaps.

Source mode also rejects newly imported vertex IDs that would take over an
existing target Bevel mask reference. Edit/apply that target stack, or choose
explicit evaluated baking when a static snapshot is intended.

Sources with independent animation, shape keys, or modifiers need **Bake
evaluated**. This explicitly snapshots all inputs, including the target, at
the current scene frame. Choose Viewport or Render evaluation. Baking freezes
the target's current transform and replaces its modifier stack, shape keys,
and transform tracks with the evaluated mesh. Save a project copy when retaining
the original editing setup is useful; undo restores it within the session.

## Python and agents

The commands are `mesh.detach_faces` and `scene.attach_objects`.
`mesh.detach_faces` accepts `object_id`, `face_ids`, `name`, and optional
`copy=false`; `scene.attach_objects` accepts `target_object_id`, `object_ids`,
optional `bake_evaluated=false`, and optional `evaluation_target="viewport"`.
Use explicit source IDs and the usual project/revision guards.

`ObjectDetached` returns the new `object_id`, `source_object_id`, `copied`,
`source_removed`, face/vertex IDs, and the source topology change for a move.
Nonempty `source_vertex_splits` and `detached_vertex_splits` report
`{source_id,target_id}` mappings for independently owned fan vertices.
`ObjectsAttached` returns the target `object_id`, removed source IDs, component
remaps, and whether evaluated data was baked. Query IDs again after attachment.

The SDK exposes synchronous and asynchronous helpers, object handles, and
generated typed command methods. CLI batches and MCP `ezee_execute` accept the
same commands. Run `examples/object_combine_model.py` for source/result
projects, journal replay, and a CPU render. Portable Windows builds include
`START_OBJECT_COMBINE_DEMO.cmd`.

![Detached cap and attached handle comparison](images/object-combine-render.png)

## Limits

These tools preserve the polygon-loop kernel's topology rules. Detach splits
disconnected fans at shared vertices and duplicates corresponding shape-key
positions. Attach keeps separate source components; it does not
repair intersections or transfer independent source animation into the target.
Evaluated baking must still yield valid editable/renderable geometry for the
operation and its remaining stack.
