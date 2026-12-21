# Component selection

Selection works on stable source IDs, before modifiers. Object mode persists a
sorted multi-object selection set plus one active-object focus; component editing
continues to target the active object. Component selections are saved in the
native project and are undoable transactions.

## Humans

In Object mode, drag with **Select** or **Box select**. A replace gesture selects
all visible objects enclosed by the rectangle; Shift adds and Ctrl subtracts.
The frontmost selected object becomes active, while the remaining selected
objects retain a distinct selection highlight. A replace drag over empty space
clears the object set; empty Shift/Ctrl drags leave it unchanged. Component
operations still use the active object until their multi-object semantics are
defined.

Choose Vertex, Edge or Face mode, then the Select or Box select tool. Drag a
rectangle to replace the selection; Shift adds and Ctrl removes. A vertex must
be enclosed, an edge must have both endpoints enclosed, and a face must have
every corner enclosed. The rectangle is a window selection in either drag
direction; crossing and circle selection remain planned.

Choose **Lasso select** or press **Shift+B** in any of the four profiles to
draw a freehand polygon instead. Release closes the polygon and selects the
enclosed source components. Shift adds, Ctrl subtracts, and Escape cancels.
Edges must be fully inside, and faces must have every boundary segment inside
the polygon, including around concave notches. The lasso shares Select through,
undo, active-object scope, and cancellation guards with box selection.

Visible-only box/lasso selection is the default. It tests vertices, edge midpoints,
and face centers against all visible source-cage surfaces. Select through
includes occluded components and is useful for selecting a whole cross section.
The toggle affects box and lasso selection; ordinary clicking continues to pick visible
components. Occlusion uses the current frame, displayed transform and isolated
shape cage. Hidden objects are excluded. Escape, focus loss, a revision/mode/
camera/viewport change, or switching tools cancels the rectangle without editing
the document. Release commits one undo step; an unchanged selection adds none.

The left selection controls and F3/context menu provide All, None, Invert, Grow,
Shrink and Linked. Edge mode also provides Boundary, Loop and Ring.

- Grow adds one edge-connected layer (vertices and faces) or one endpoint-linked
  layer (edges). Shrink keeps members whose existing neighbors are all selected;
  an open boundary does not introduce an imaginary unselected neighbor.
- Linked floods the same adjacency. Face regions connect across shared edges,
  rather than across a single touching vertex.
- Boundary follows connected boundary edges from the seeds. Empty seeds select
  all open boundary edges. Interior seeds are rejected.
- Loop continues across regular interior four-valence vertices using the edge
  that shares no incident face with the incoming edge. It follows boundary loops
  at boundary vertices and stops at extraordinary poles or ambiguous junctions.
- Ring crosses opposite edges in quads, terminating at non-quads or boundaries.
  Multiple seeds produce the union; already visited edges terminate closed rings.

All selection expansion includes the seeds and is independent of seed ordering.
The source geometry, UVs, materials, modifiers, animation and named sets remain
unchanged. Shape-target isolation supports these same selection tools.

## Agents

`selection.modify_components` accepts `object_id`, `mode` (`vertex`, `edge`,
`face`), `operation` (`all`, `none`, `invert`, `grow`, `shrink`, `linked`,
`boundary`, `loop`, `ring`) and optional `seeds` with `vertices`, `edges`, and
`faces` arrays. Seeds must match the mode, refer to live source IDs, and contain
no duplicates (including reversed duplicate edges). Boundary/Loop/Ring require
Edge mode. Results use the normal Changed envelope; inspect `selection` for
sorted resulting IDs. Explicit seeds make the operation independent of another
client's current selection. Invalid inputs roll back the whole transaction.

```python
app.modify_component_selection(cube, "edge", "ring",
    seeds={"edges": [{"from": 1, "to": 2}]})
app.modify_component_selection(cube, "face", "all")
```

Use `app.commands.selection_modify_components(...)` for the generated typed
facade, `ezee run` for JSON command batches, or MCP `ezee_execute`. Dry runs,
project/revision guards, undo/redo and command-journal replay follow the shared
command contract. Native actions are discoverable through the public registry.
