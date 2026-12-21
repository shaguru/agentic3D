# Fill holes and triangulate faces

These commands edit stable source topology before modifiers. They use the same
validated transaction, preview, undo/redo, save, and replay path in the native
editor, CLI, Python SDK, and MCP. They require removing shape keys first, as do
the other topology tools. Vertex positions and IDs do not change.

## Editable topology representation

The current `.ezee` mesh stores stable `Vertex` records and `Face` records. A
face stores one ordered, closed polygon loop of vertex IDs; an edge is the
canonical endpoint pair derived from adjacent loop corners. `Mesh::half_edges()`
builds the directed adjacency view on demand. Each directed half-edge records
its source and destination vertices, owning face, `next`, `previous`, and an
optional reversed `twin`. `Mesh::edges()` publishes the corresponding
undirected edge inventory and its incident face IDs. These arrays are derived
views, so array positions are never API identities.

Boundary edges are valid: a missing twin marks an open boundary. A closed
manifold edge has two opposite twins. Duplicate directed uses, inconsistent
winding, non-manifold edge incidence, degenerate loops, missing vertices, and
invalid vertex fans are rejected by validation before a transaction commits.
The render path triangulates each supported polygon into separate render
triangles; it does not replace the editable polygon loop.

A face currently has **no persisted hole contours**. A mesh may therefore retain
an opening as multiple boundary loops belonging to different faces, but a single
face cannot contain an outer loop plus inner loops. `Fill holes` consumes one
complete selected boundary loop and creates one or more ordinary faces; it does
not encode a hole in a face. Nested, touching, non-planar, and overlapping
loops are refused atomically. Grid fill and general faces-with-holes remain
explicit future work. This policy is part of the file contract: an unknown
`holes` field is rejected instead of being silently dropped.

## Fill holes

In Edge mode, select every edge of one or more complete open boundary loops.
Use **Boundary** to extend a seed around one hole, or **Select all boundary
edges** when every boundary is intended. Choose **Fill holes…** in Properties,
search for it with F3, or press **Ctrl+Shift+F**. This is an EZEE convenience
binding in all four profiles; it is not a claim of exact source-app parity.

The operation panel shows a disposable candidate. **Apply** or **Save** commits
the candidate as one undo step and selects the new faces. Apply switches to
Face mode. **Cancel / Close** and Escape discard the preview. Invalid input
shows the committed geometry and the reason for failure. Pending previews
participate in dirty tracking and block live-agent writes with `ui_busy`.

- Input must contain 3–2048 unique explicit boundary edges in one object.
  Endpoint direction and input ordering do not affect the result. Empty,
  incomplete, interior, stale, duplicate, branching, or touching selections fail
  atomically. No boundary is inferred from an empty list.
- Loops must be planar and simple. Convex boundaries produce one ngon unless
  **Triangulate convex caps too** is enabled. Concave boundaries and boundaries
  containing collinear corners use deterministic ear clipping. Every boundary
  vertex is retained, and cap winding opposes the existing boundary half-edges.
- Coplanar caps that overlap or nest, and caps overlapping existing coplanar
  source faces, are rejected. This catches filling the outer perimeter of an
  existing sheet and overlapping caps on nested loops. Select the intended
  inner hole, or use Bridge to connect two loops. Non-planar boundaries should
  be flattened or bridged. Grid fill and surfaces with holes remain planned.
- Existing faces, material assignments, UV seams, and corner normals are
  preserved. New faces use the object's fallback material, or an explicitly
  chosen existing zero-based material slot. When the source has UV0, caps gain
  planar UVs at one tile per meter with a loop-local origin. This creates a new
  island; it does not stitch surrounding UV seams. New caps are flat shaded
  unless a later normal modifier evaluates them.
- The entire source must satisfy the planar editable kernel. Global surface
  intersections, including intersections between non-coplanar caps or remote
  surfaces, remain outside the current validator. Fill is not automatic mesh
  repair or a watertight-volume classifier.

`mesh.fill_holes` takes `object_id`, `edges`, optional `triangulate` (default
`false`), and optional `material_slot` (default `null`, object fallback). Its
`TopologyChanged` result reports `created_faces` and `selected_faces`; no
existing faces or source vertices are retired. Existing named component sets
remain valid.

## Triangulate faces

In Face mode, select source faces and choose **Triangulate faces…** in
Properties or F3, or press **Ctrl+T** in any profile. Preview, Apply, Save,
Cancel, and undo use the same panel contract as Fill.

`mesh.triangulate_faces` takes `object_id` and a nonempty list of unique
`face_ids`. Each polygon uses the same deterministic first-corner fan as the
render mesh. Planar convex polygons and convex renderable non-planar source
polygons are supported. Each triangle copies its source corner UVs, corner
normals, and material slot exactly. No smoothing or UV seam is inferred.

Existing triangles keep their IDs and attributes. Other selected faces retire
their IDs, allocate new triangle IDs in sorted source-face order, and return
`face_remap` with each source face's children. Resulting triangles, including
pre-existing selected triangles, become the face selection. Named sets holding
retired faces are invalidated atomically and restored by undo. Boundary edge
and vertex identities remain valid. Repeating the command on triangles changes
no geometry or IDs, though an explicit command still creates a history step
like other core commands.

Both commands validate the full modifier stack for viewport and render. A
new diagonal can make an all-edge rounded Bevel invalid because it is coplanar;
the whole edit then rolls back. Remove or adjust that modifier before retrying.
No schema migration is needed: the project stores ordinary faces and attributes
in the existing native schema 14.

## Agents and reproducible examples

```python
from ezee import Client

with Client(binary="./ezee.exe") as app:
    box = app.create_cube("Repair example")
    app.delete_faces(box, [10])
    boundary = [e["edge"] for e in app.edges(box) if len(e["faces"]) == 1]
    cap = box.fill_holes(boundary)["change"]["created_faces"]
    triangles = box.triangulate_faces(cap)
    app.save("./repaired.ezee")
```

The generated typed methods are `app.commands.mesh_fill_holes(...)` and
`app.commands.mesh_triangulate_faces(...)`. For CLI batches use `ezee run`
with the same command names; MCP uses `ezee_execute`. Native panel actions are
`ui.fill_holes` and `ui.triangulate_faces` and open a preview rather than
committing immediately. Query the command registry for full argument/result
schemas. Dry-run and project/revision guards follow the shared contract.

Run `python examples/topology_model.py --binary target/release/ezee.exe` for
source and repaired projects, journal replay verification, and a CPU render.
Portable builds include **START_TOPOLOGY_DEMO.cmd** for the open-box source.

## Validation and cost

`crates/ezee-core/tests/topology_edit.rs` covers concave/collinear loops,
multi-loop winding, deterministic input ordering, overlap/nesting and malformed
input, allocation exhaustion, material/shape/modifier guards, attribute
preservation, dry-run, history, named sets, persistence, and journal replay.
Native tests cover command routing, context-aware shortcuts in every profile,
disposable preview and one-step commit. `--smoke-topology` runs the full native
preview/save/cancel/agent-guard fixture for both tools across all four profiles
before displaying a cap preview.

Fill derives boundary adjacency once. Loop intersection checks are quadratic;
ear clipping is quadratic for ordinary loops and can be cubic in its worst
case. Coplanar-overlap checks scale with cap triangles and coplanar source
triangles. Face triangulation emits `n-2` triangles per polygon, followed by
the existing full mesh/stack validation. Work is synchronous and bounded by
the fill input limit; general background modeling jobs remain planned.

The ignored `topology_edit_benchmark` measures a 1024-edge cap on a
2048-vertex/1024-wall source. Run it in release mode with `--ignored
--nocapture`; measured results are recorded in `docs/PROGRESS.md`.
