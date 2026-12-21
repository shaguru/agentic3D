# Extrude and inset options

The legacy `mesh.extrude` and `mesh.inset` commands retain their original
arguments, behavior, and deterministic component IDs. Their additive option
commands share the same transactional command engine and `TopologyChanged`
result. Agents can discover both JSON Schemas through `command.registry` or
`ezee commands mesh.inset_options --json`.

## Extrusion

`mesh.extrude_options` takes `object_id`, explicit `face_ids`, and signed
`distance`, plus optional `individual` (default `false`) and `direction`
(default `null`). Distances and directions use object-local coordinates.

| Mode | Result |
|---|---|
| `individual: false`, no direction | Existing region extrusion: shared cap vertices use averaged selected face normals; only the selected region boundary gets walls. |
| `individual: true`, no direction | Each face gets separate cap vertices and a full wall ring, displaced along its own normal. |
| Any mode with `direction: [x,y,z]` | The finite nonzero direction is normalized; every cap corner moves by signed distance along that direction. |

Individual extrusion accepts adjacent faces. Each selected face owns a wall
along every source edge, including shared selected edges. Coplanar adjacent
faces consequently have coincident internal walls; choose region mode when
you want a connected raised surface. Face normals and cap UV corners retain
their source orientation. Walls inherit their source material slot and unfold
UVs using the source edge's texture density. Lineage maps each retired source
face to its replacement cap; selected faces are those caps.

## Inset

`mesh.inset_options` takes `object_id`, explicit `face_ids`, and `amount`, plus
optional `percentage` (default `false`) and `individual` (default `true`).

| Option | Meaning |
|---|---|
| `percentage: false` | Positive absolute distance in object-local scene units; boundary lines move inward by this distance. |
| `percentage: true` | Linear shrink fraction greater than `0.000001` and less than `1`. `0.25` retains 75% of the original dimensions about the area centroid. It is a fraction, not a value from 0 to 100. |
| `individual: true` | Inset every selected convex source face independently. Default distance mode exactly matches `mesh.inset`. |
| `individual: false` | Inset the outside boundary of each edge-connected selected region once; preserve the selected faces' internal cap tessellation. |

Region inset currently accepts coplanar, equally oriented faces with one
simple convex outside boundary per connected region. Collinear boundary
segments and interior vertices, including plane grids, are supported. Separate
regions are processed independently and may lie on different planes. Holes,
concave boundaries, closed surfaces without an outside boundary, and folded
regions reject with an explanatory error. Use individual mode for those face
selections where applicable.

Absolute region inset offsets each outside boundary edge by a true distance.
Mean-value interpolation moves internal vertices with the boundary while
retaining the original cap tessellation. The resulting polygons must still
pass the editable kernel's convex, planar, manifold validation. Large offsets
that collapse a cap or ring reject atomically.

Each ring inherits the material slot of its owning boundary face; every cap
inherits its source face's slot. UVs sample that same source face's fan chart
at the new corner position. If a region corner crosses its original
tessellation cell, its UVs extrapolate the closest source fan triangle.
Existing face seams remain independent. Source faces map to their owned ring
faces and replacement cap in `change.face_remap`.

## Python

```python
from ezee import Client

with Client(binary="ezee.exe") as app:
    grid = app.create_plane("Panel", width=4, length=2,
                            segments_x=2, segments_y=2)
    source_faces = [face["id"] for face in grid.inspect()["mesh"]["faces"]]
    caps = grid.inset(source_faces, 0.2, percentage=True, individual=False)
    caps = grid.extrude(caps, 0.5, direction=[0, 0, 1])
    app.save("panel.ezee")

    cube = app.create_cube("Separate panels")
    caps = cube.extrude([10, 14], 0.25, individual=True)
```

The same keyword options work through `Client`, object handles, async
`AsyncClient`, and async object handles. Generated typed methods are
`app.commands.mesh_extrude_options(...)` and
`app.commands.mesh_inset_options(...)`. Helpers retain the legacy command
names when all options use their original defaults.

```json
{
  "command": "mesh.inset_options",
  "args": {
    "object_id": 1,
    "face_ids": [10, 11, 12, 13],
    "amount": 0.2,
    "percentage": true,
    "individual": false
  }
}
```

Use the actual inspected source IDs rather than assuming primitive IDs.
Commands never infer face targets from the current UI selection. Duplicate,
missing, and empty targets, non-finite numbers, zero extrusion distance, zero
direction, and unsupported geometry leave the scene, selection, history,
revision, and allocators unchanged. All modes support dry-run prediction,
undo/redo, save/reopen, and public command-journal replay. Existing shape-key
and modifier topology guards also apply.

## Native controls

In Face mode, choose **Extrude…** or **Inset…** in Properties, F3, or the
viewport context menu. Extrude has **Individual faces** and a **Surface normals**
or **Local direction** selector with X/Y/Z fields. Inset has **Individual faces**
and **Percentage** toggles. Its percentage field displays 20% while the shared
command receives `amount: 0.2`.

Defaults retain the legacy commands; selecting an advanced option uses the
matching options command. Every mode shares disposable preview, Apply, Cancel,
Reset values, atomic Save, and undo/redo. A zero direction or invalid region
clears the candidate and shows the error without changing the source.

Run `python examples/extrude_inset_model.py --binary target/release/ezee.exe`
to create, save/reopen, replay, and render an example.
The portable build opens the source grid with **START_EXTRUDE_INSET_DEMO.cmd**;
the finished scene is `samples/extrude-inset.ezee`.

![Native percentage inset preview](images/extrude-inset-options.png)

![Rendered region and individual modeling example](images/extrude-inset-render.png)
