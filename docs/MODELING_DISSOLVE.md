# Dissolve edges and vertices

Dissolve removes components while rebuilding the surrounding surface. Use it
to remove a triangulation diagonal, simplify a planar face region, or remove
unneeded vertices. Delete removes incident faces; Weld merges nearby vertices.

## Native workflow

In Edge or Vertex mode, select source components and choose **Dissolve** in
Properties or search for it with F3. The operation panel displays a disposable
preview. **Apply** commits one undo step. **Cancel / Close** or Escape discards
the candidate. Save includes an active valid preview atomically. Invalid input
keeps the committed document intact and displays the reason for rejection.

The native action is `ui.dissolve`. It uses the active component mode and opens
the panel; agents can instead execute the explicit mesh commands below. A
successful commit switches to Face mode and selects the replacement faces.

## Edge dissolve

`mesh.dissolve_edges` takes `object_id` and a nonempty list of unique `edges`.
An edge is identified by its canonical source endpoint IDs. Reversing endpoint
direction or input order does not change the result.

Selected edges must be interior edges with two incident faces. Their connected
face regions must form simple planar surfaces. The result keeps the outer
boundary, removes the selected divisions, and creates replacement faces with
consistent winding. A strictly convex boundary becomes one polygon. Concave
or collinear boundaries use deterministic triangulation; its diagonals must not
recreate the edges requested for removal.

Each affected region has at most 256 retained boundary vertices. Only the affected
region must be planar; unrelated renderable geometry is retained.

Boundary edges, holes, touching boundaries, nonplanar regions, incompatible
corner attributes/materials, and ambiguous internal divisions reject the whole
operation. Dissolve does not flatten geometry or infer deletion of additional
unselected divisions.

## Vertex dissolve

`mesh.dissolve_vertices` takes `object_id` and a nonempty list of unique
`vertex_ids`. It rebuilds the selected vertices' incident face regions and
removes the requested vertices. Planar interior fans and simplifiable boundary
vertices are supported when the surviving boundary forms a valid surface.

Removing a boundary corner connects its surviving neighbors and can change the
outline. Collinear boundary-point cleanup retains the outline. Inspect the
preview before applying either case.

Overlapping incident fans merge. Distinct fans keep the divisions between
them, so removing boundary midpoints may leave triangles rather than one ngon.

Selecting too many vertices to leave a face, creating a hole or self-crossing
boundary, crossing material/attribute seams, or combining incompatible surface
fans rejects atomically. Retained vertices keep their original positions.

## Attributes, history, and animation

Both commands return `TopologyChanged`: affected face lineage, created and
retired component IDs, removed edges, and the resulting selection. Source
vertices still needed by the resulting surface retain their IDs. Named
component sets containing retired members invalidate atomically; undo restores
them with the geometry.

Replacement faces preserve compatible material assignments and retained corner
UVs/normals. A removed division can change interpolation inside a face even
when boundary values remain identical. Incompatible seams are rejected rather
than silently merged. Both viewport and render modifier stacks validate before
commit; a stale explicit modifier mask makes the entire edit fail safely.

Shape-key compatibility is validated with the same topology operation on
target cages. An edit that cannot preserve valid targets rejects atomically.
Transform tracks, shape weights, and unrelated objects stay attached to their
existing IDs. No project migration is needed: dissolved geometry stores
ordinary faces and attributes in the current native schema.

## Python and agents

```python
from ezee import Client

with Client(binary="./ezee.exe") as app:
    panel = app.create_plane("Panel", width=2, length=2)
    source_faces = [face["id"] for face in panel.inspect()["mesh"]["faces"]]
    panel.triangulate_faces(source_faces)
    diagonals = [entry["edge"] for entry in app.edges(panel)
                 if len(entry["faces"]) == 2]
    result = panel.dissolve_edges(diagonals)
    app.save("./simplified.ezee")
```

The sync helpers are `Client.dissolve_edges`, `Client.dissolve_vertices`, and
the corresponding `ObjectHandle` methods. Async clients and object handles
expose the same awaitable methods. Generated methods are
`app.commands.mesh_dissolve_edges(...)` and
`app.commands.mesh_dissolve_vertices(...)`. CLI `ezee run` and MCP
`ezee_execute` accept the same explicit command fields. Dry-run and
project/revision guards use the shared command contract.

Run `examples/dissolve_model.py` for a saved/reopened example, journal replay,
and a CPU render. Portable builds include `START_DISSOLVE_DEMO.cmd`.

## Current scope

Dissolve is a synchronous source-mesh operation. Constrained triangulation is
bounded by the per-region boundary limit and can require cubic work; large
background modeling jobs remain planned. Arbitrary curved-surface
retopology, face holes, automatic seam resolution, global intersection repair,
Knife, Connect, and Quadrangulate remain separate roadmap work.
