# Bevel on open surfaces

Open meshes have two explicit bevel workflows. **Boundary corners** trims
selected border vertices inside the surface. **Open interior edges** bevels
selected edges that have two incident faces while keeping the object's existing
border open. A separate **Roll boundary edge** tool extends a single polygon
into an open lip. Existing closed-only commands keep their prior behavior.

![Boundary-corner preview and custom profile controls](images/bevel-boundary.png)

## Boundary corners

Select vertices in Vertex mode, open Bevel, and choose **Boundary corners**.
Width measures distance along each of the two boundary rays from the original
corner. Segments, scalar profile, custom profile curves, and optional overlap
clamping control the cut. A single segment is a straight chamfer. Multiple
segments approximate the curve with straight border edges; this is faceted
source geometry.

The selected vertex must have one connected planar incident face fan, two
boundary neighbors, and a convex corner. All incident faces participate, so
triangulated or subdivided fans are supported. Cuts share intersection vertices
across the fan's original internal edges. Adjacent selected corners must leave
a valid surviving span. Concave corners, folded fans, isolated vertices,
non-manifold topology, and collapsed cuts reject atomically.

The operation cuts material away from the border and retains the sheet as an
open surface. It creates no thickness, lifted skirt, or solid cap. If the source
has UVs, each clipped face inherits its original island. Boundary-ray ordering
is canonical by neighbor ID, so an asymmetric custom curve does not flip when
the selection order changes.

The command is `mesh.bevel_boundary_vertices` with `object_id`, `vertex_ids`,
`width`, `segments`, `profile`, optional `profile_curve`, and optional
`clamp_overlap`. Its `BevelApplied` result reports requested/effective width,
whether clamping occurred, and normal topology lineage. Miter controls apply
to edge bevels; they are not parameters for the in-surface boundary-corner cut.

## Open interior edges

Select edges in Edge mode, open Bevel, and choose **Open interior edges**.
Each target must still have exactly two incident faces and a convex
non-coplanar angle. Width is the perpendicular setback in the incident face
planes, matching the existing closed-edge tool. Segments, scalar/custom
profiles, miter selection, and local overlap clamping use the shared solver.

The object may have open borders, including at selected-edge endpoints. New
cut contours produce only the bevel strips required by the selection. Existing
boundary loops and unrelated geometry remain open and intact. A selected edge
with one incident face rejects: the second face needed to define its bevel
cross-section is absent. Use Boundary corners to round the border's outline,
or add thickness explicitly with Solidify before beveling a solid.

The command is `mesh.bevel_edges_open` with `object_id`, `edges`, `width`,
`segments`, `profile`, optional `miter`, optional `clamp_overlap`, and optional
`profile_curve`. It returns `BevelApplied`. Source edge references are canonical
endpoint IDs; rediscover them after applying topology changes.

## Roll a single sheet edge

In Edge mode, select one edge of a single planar polygon. In Properties choose
**Roll boundary edge…**. Set the radius (greater than 0.000001 object units)
and 1–16 segments. Choose the side relative to the face normal: on an XY plane
facing +Z, **Along normal** bends toward +Z and **Against normal** toward −Z.
Reversing the selected endpoints does not flip the result.

Preview the quarter-circle, then Apply or Cancel. Apply adds one editable quad
per segment, keeps the source polygon, and selects the new lip edge. Undo
restores the original sheet. Each strip inherits the face material and extends
its UV charts by distance along the unfolded arc. The sheet stays open.

```python
sheet = app.create_plane("Rolled sheet", width=4, length=2)
edge = sheet.edges()[0]["edge"]
app.commands.mesh_roll_boundary_edge(object_id=int(sheet), edge=edge,
                                     radius=0.25, segments=4, side="against_normal")
```

The selected edge must support the polygon: all other corners must lie strictly
on its interior side. Loose vertices and folded or collapsed UVs at the target
edge are rejected. Rolling edges on subdivided sheets or continuing a roll
around a corner remains open work.

## A rounded rim on a sheet with thickness

If the part should have thickness, put Solidify **before** a masked Bevel.
On a rectangular sheet the first modifier creates a side wall beside each
original border edge. The second can then round the junction on the outer
surface. The editable source remains a four-corner sheet. For example:

```python
sheet = app.create_plane("Panel rim", width=2, length=2)
rim = next(e["edge"] for e in sheet.edges() if len(e["faces"]) == 1)
sheet.add_solidify(.25)
sheet.add_bevel(.04, segments=2, edge_mask=[rim])
```

This example rounds one rim, not both sides or every border. For the first
edge on this fixture, the evaluated mesh has 17 vertices, 23 faces and zero
open edges. Removing Bevel returns the plain shell; removing Solidify as well
returns the sheet. If the part must remain a zero-thickness sheet, use
**Boundary corners** for its silhouette or **Roll boundary edge** for a curved lip on a single polygon.

## Modifiers, history, and persistence

The Bevel modifier's `boundary_mode` is one of `closed_only`,
`open_interior_edges`, or `boundary_vertices`. Closed only is the default.
Non-closed modes require an explicit corresponding edge or vertex mask. An
empty mask never silently becomes an open-surface all-edge operation. The
modifier evaluates after shape keys and preserves the editable source cage.

Native preview, Apply, Reset, Cancel, atomic Save, and undo/redo use the same
candidate as the agent commands. Invalid geometry leaves the committed scene,
selection, history, and allocation watermarks intact. Destructive topology
changes follow the existing shape-key guard; use a modifier to keep the shape
cage editable. Both viewport and render modifier stacks validate before commit.

Schema 18 persists the new modifier policy. Schemas 1–17 gain `closed_only` in
memory; opening them does not rewrite their files. The custom profile sample
contract is unchanged: 2–17 normalized samples, exact endpoints, monotone
factors, strict clockwise convex turns, and `segments = samples - 1`.

## Python, CLI, and MCP

```python
from ezee import Client

with Client(binary="./ezee.exe") as app:
    sheet = app.create_plane("Rounded sheet", width=2, length=2)
    vertices = [vertex["id"] for vertex in sheet.inspect()["mesh"]["vertices"]]
    sheet.add_bevel(.2, segments=8, vertex_mask=vertices,
                    boundary_mode="boundary_vertices")
    app.save("./rounded-sheet.ezee")
```

`ObjectHandle.bevel_vertices(..., boundary=True)` and
`Client.bevel_vertices(..., boundary=True)` execute the explicit boundary
command. `bevel_edges(..., allow_open=True)` executes the open-mesh interior-edge
command. Omitted flags preserve the legacy command/result path. Async clients
and object handles expose the same awaitable helpers.

Generated methods are `app.commands.mesh_bevel_boundary_vertices(...)` and
`app.commands.mesh_bevel_edges_open(...)`. CLI batches and MCP `ezee_execute`
accept these same commands and fields, with the existing dry-run and
project/revision guards. Run `examples/bevel_boundary_model.py` for a portable
source/result pair, journal replay, and CPU rendering. Windows packages include
`START_BEVEL_BOUNDARY_DEMO.cmd`.

![Rounded sheet corners and an open interior-edge bevel](images/bevel-boundary-render.png)

## Current limits

Rolling multi-face sheet borders or joined corners, arbitrary concave or saddle miters,
nonconvex profile curves, smoothing patches, and global distant-surface
intersection prevention remain separate work. Overlap clamping handles supported
local width collisions; it is not a general mesh-intersection solver.
