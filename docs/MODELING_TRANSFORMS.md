# Component transforms

## Explicit object-origin placement

`scene.set_origin` moves an object origin to an explicit mesh-local pivot while
preserving world-space geometry at the current frame and at every authored
transform keyframe. Mesh vertices and shape-key vertices are shifted by the
pivot; the base transform translation and each transform-key translation are
adjusted by the transformed pivot offset. The command validates a cloned
candidate before publication, so failures leave the scene and history unchanged.

Objects with modifiers are rejected because modifier behavior can depend on
local-space origin. Pivot coordinates must be finite. The agent/API command accepts
any finite local pivot; the native object-transform panel exposes the bounded
**Origin to bounds center** workflow. Orientation and other transform-center modes
remain separate roadmap work.

```json
{
  "command": "scene.set_origin",
  "args": {"object_id": 1, "pivot": [0.5, -0.25, 0.75]}
}
```

## Multi-object object-mode transforms

`scene.transform_objects` applies explicit final transforms to a sorted batch of
objects. Each update contains an existing `object_id` and a complete `transform`
with `translation`, `rotation_degrees`, and `scale`; omitted or partial TRS
values are not inferred. The command validates every update before changing any
object, rejects empty, duplicate, missing, or non-finite inputs atomically, and
returns changed IDs in canonical order.

```json
{
  "command": "scene.transform_objects",
  "args": {
    "updates": [
      {"object_id": 1, "transform": {
        "translation": [1, 0, 0],
        "rotation_degrees": [0, 0, 15],
        "scale": [1, 1, 1]
      }},
      {"object_id": 2, "transform": {
        "translation": [1, 0, 0],
        "rotation_degrees": [0, 0, 15],
        "scale": [1, 1, 1]
      }}
    ]
  }
}
```

The command is undoable, revision guarded, persisted, included in the scene
digest, and replayable through saved command logs. It preserves the selected
object set, active-object focus, and component selection. In the native object
tool, Move, Rotate, and Scale compute a local delta from the active object and
send the resulting final transforms for every selected object when Auto Key is
off. Auto Key continues to use the existing animation-key path.

`mesh.transform_components` applies one affine transform to explicit source
vertices, edges, or faces while retaining the editable topology. Edges contribute
both endpoints and faces contribute every corner; shared vertices are transformed
once. The command is atomic, undoable, revision guarded, journaled, and safe to
preview with `dry_run`.

```json
{
  "command": "mesh.transform_components",
  "args": {
    "object_id": 1,
    "targets": {"faces": [10]},
    "transform": {
      "translation": [0, 0, 0.25],
      "rotation_degrees": [0, 0, 0],
      "scale": [1.1, 1.1, 1]
    },
    "space": "local"
  }
}
```

`local` is the default and uses object-local mesh coordinates. `world` converts
through the object's evaluated transform at the current frame, so an agent can
edit a rotated object without guessing its local axes. If `pivot` is omitted,
the command uses the mean of the unique selected source vertices. Set `pivot` in
the chosen space for a fixed modeling center. The transform is applied in scale,
rotation, translation order around that pivot.

Shape-key vertex targets receive the same affine change so the deformation stays
aligned with its edited basis. UVs, face IDs, vertex IDs, modifiers, and mesh
topology remain intact. A topology or modifier validation failure rolls back the
entire command. Component transforms currently operate on the source cage;
modifier evaluation and rendering use the resulting source mesh normally.

Stored corner normals are cleared after a geometry edit so shading cannot use
stale directions; a Weighted Normal modifier recalculates them on evaluation.
Non-planar convex faces use the existing deterministic render triangulation.
Commands that require planar convex faces (including inset, extrude, loop cut,
and bevel) can reject a non-planar edited cage. Concave/self-intersecting faces,
collapsed geometry, and non-positive scale are rejected atomically; global
intersections between distant faces are not yet detected.

The native editor uses the same Move, Rotate, and Scale tools in Vertex, Edge, and
Face modes. Numeric edits in the Properties panel and axis-gizmo drags create one
undo step. Object mode continues to edit the object's transform and animation
keys. Component transforms are exposed by the CLI command runner, Python SDK,
JSON-RPC, and MCP through the generated command registry.

Changing component mode or selection discards an unapplied component preview.
Escape/Reset cancels it, and Escape/focus loss during an axis drag restores the
numeric draft from before that gesture. Save commits a valid pending component
draft together with other pending property edits in one transaction. Failed
validation or failed disk writes preserve the document and drafts. Auto-key
continues to author object transform keys; component edits change basis and
shape-key targets without inserting animation keys.

Run `python examples/component_transform_model.py --binary target/release/ezee.exe`
for a saved/reopened, rendered tapered-box fixture. The portable Windows package
includes it as `samples/component-transforms.ezee` and opens it with
`START_COMPONENT_DEMO.cmd`.


