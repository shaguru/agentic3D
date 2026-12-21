# Connect selected edges

`mesh.connect_edges` implements selected-edge Connect on the editable source
mesh. It splits only the explicit selected edges and joins their new points
across each incident face containing exactly two selected edges. It supports
interior edges, boundary edges, connected selections, closed rings, and
disconnected valid selections. It does not grow the selection or traverse
unselected edges as Loop Cut does.

```json
{
  "command": "mesh.connect_edges",
  "args": {
    "object_id": 1,
    "edges": [
      {"from": 1, "to": 5}, {"from": 2, "to": 6},
      {"from": 3, "to": 7}, {"from": 4, "to": 8}
    ],
    "segments": 2,
    "slide": 0.25
  }
}
```

`edges` must contain 2–2048 unique existing source edges. `segments` defaults
to 1 and accepts 1–64 cuts per selected edge. `slide`
defaults to 0 and accepts finite values in `[-0.99, 0.99]`. As with multiple
Loop Cut, cut `i` (one-based) is located at
`(i + slide) / (segments + 1)` along its oriented source edge. Cuts must remain
inside `[0.00001, 0.99999]`; there is no endpoint clamping. Positive slide moves
toward the higher-ID endpoint of the smallest selected edge in each connected
selection. That side is propagated across the selected face pairs so that
multiple cuts and slide stay continuous across changing source endpoint IDs.
Request order and reversed edge endpoints do not change the output.

The supported source is a valid manifold/boundary mesh of planar convex
polygons. A face with two selected edges is split into `segments + 1` planar
children, including triangles and ngons when the children validate. Each
selected edge must participate in at least one such face. A face with more
than two selected edges rejects the whole edit as an ambiguous branch. An
inconsistent side orientation around a selected ring also rejects; no cut is
silently dropped or expanded to resolve it.

Faces with just one selected edge are endpoint faces. They are deterministically
triangulated after the new edge vertices are inserted. This keeps all incident
faces attached to the same split vertices without T-junctions, and respects the
editable kernel's restriction against collinear ngon corners. Endpoint
triangulation may introduce support diagonals; those diagonals are not part of
the resulting edge selection.

Existing vertices and completely untouched faces retain their IDs and exact
attributes. Every retired face maps to its children through `face_remap`.
Each split edge reports `split_edges` for one cut or a canonical endpoint-ordered
`edge_chains` entry for multiple cuts. New vertices are allocated in sorted
source-edge order, followed by child faces in sorted source-face order.
`selected_edges` contains exactly the new connecting chords; selected vertices
and faces are empty.

Each child inherits its source material slot. Existing UV and authored normal
corners are copied exactly; new edge corners interpolate the two endpoint
values independently per source face, preserving seams and partial mapping.
Interpolated normals are normalized; a cancelling or non-finite normal rejects
the operation. Unmapped faces remain unmapped. Unsupported polygons,
precision-collapsed children, missing/duplicate edges, invalid controls, ID
exhaustion, shape-key topology guards, or any invalid evaluated modifier result
reject the whole command without changing the scene or allocator.

Core tests cover local interior pairs, full rings with multiple nonzero slide
values, connected/disconnected sets, adjacent and separated ngon edges,
endpoint triangulation, exact source attributes, corner interpolation,
selection, dry run, preview, undo/redo, save/reopen, and command-log replay.

## Native selected-edge workflow

1. Select an object and enter **Edge** mode. Select two or more source edges
   using Shift to extend the selection or the **Selected edges** list in
   Properties. To connect a ring, select each edge that should receive a cut;
   the operation does not extend the selection automatically.
2. In Properties, choose **Connect selected edges...**. The button requires at
   least two selected edges. **Connect selected edges** is also available in
   the Operation panel's operation choices.
3. Set **Segments** to the number of connecting cuts, from 1 to 64, and **Slide**
   from -0.99 to 0.99. **Reset values** restores one segment and zero slide.
4. Enable **Preview in viewport** to inspect the candidate. A valid preview
   includes endpoint support triangles when the selection stops inside the
   source mesh. An unsupported selection or invalid controls clear the previous
   candidate and display the failure without changing the source document.
5. Choose **Apply** to commit one undo step and close the panel. The new
   connecting chords become selected and the editor remains in Edge mode.

**Cancel / Close**, Escape, or the panel's close button discards the temporary
candidate. Close the panel before choosing a different source-edge selection.
Turning preview off shows the source while retaining the pending controls.
Save uses the same guarded draft-save path as other modeling operations;
invalid candidates or failed writes leave the live document and history intact.
Undo/redo and reopening a saved project retain the resulting source topology,
attributes, and edge selection. Rendering and agents read committed geometry.

Native regressions exercise command routing, numeric controls, selection guards,
disposable preview, atomic Apply, undo/redo, and Save/reopen. These checks do not
establish native OS pointer delivery or human workflow acceptance.

## Python and agent workflow

The synchronous client and object handle expose `connect_edges`; their async
counterparts expose the same arguments with `await`. The JSON command above,
typed Python helpers, generated command surface, and MCP adapter all execute the
same core command and return its topology lineage. An agent should inspect the
source-edge inventory and pass explicit source IDs, then use `selected_edges`,
`face_remap`, and the split-edge lineage for follow-up work.

```python
from ezee import Client

with Client("target/debug/ezee.exe") as app:
    cube = app.create_cube("Connected source")
    app.uv_box_project(cube)
    edges = [{"from": vertex, "to": vertex + 4} for vertex in range(1, 5)]
    change = cube.connect_edges(edges, segments=3, slide=0.25)
    assert len(change["selected_edges"]) == 12
    app.save("artifacts/connected.ezee")
```

`app.connect_edges(cube, edges, segments=3, slide=0.25)` is the equivalent client
call. `examples/interior_connect_model.py` provides a complete authored-material
example with source/result saves, PNG rendering, undo/redo, reopen verification,
and command-log replay verification. It accepts `--binary`, `--output`, and
`--overwrite`.

## Boundary patch operation

`mesh.connect_boundary_edges` is a deliberately bounded Connect operation. It
accepts exactly two explicit source boundary edges and inserts one planar quad.
The edges must be distinct, belong to different source faces, have four unique
endpoints, use matching material slots, and leave no existing cross edge. The
candidate is validated before commit, so unsupported pairs leave the mesh,
component allocator, selection, history, and digest unchanged.

The inserted face receives a deterministic fresh component ID and is selected
for the next operation. Existing vertices and faces retain their IDs. When
both source faces carry complete UV0 or authored corner-normal arrays, the new
face copies the endpoint values in its resulting winding. A partial attribute
pair is rejected rather than silently dropping lineage. This command adds a
surface between two open edges; it does not split source edges. Use
`mesh.connect_edges` for selected-edge cuts and Bridge for complete boundary
loops. Non-planar patches and automatic vertex welding remain unsupported.

The operation is available through the typed command and participates in dry
run, undo/redo, save/reopen, and command-log replay.

## Native boundary-patch workflow

1. Select the source object and enter **Edge** mode.
2. Select exactly two boundary edges, one from each source face. Use Shift to
   add or remove the second edge, or use the **Selected edges** list in
   Properties. Each edge must have only one incident face; the two edges must
   not share a vertex.
3. In Properties, choose **Connect boundary edges...**. The button requires two
   selected edges. The Operation panel also includes **Connect boundary edges**
   in its operation choices.
4. Inspect the candidate with **Preview in viewport** enabled. The panel reports
   unsupported pairs, including non-planar patches, mismatched material slots,
   existing cross edges, and incomplete UV or corner-normal lineage. A failed
   preview clears any previous candidate and keeps the source document intact.
5. Choose **Apply** to commit one undo step and close the panel. The new quad
   is selected and the editor switches to Face mode for the next operation.

The candidate is temporary. **Cancel / Close**, the window close button, or
Escape discards it without changing source geometry or history. Connect has no
numeric parameters, so **Reset values** leaves the two source edges unchanged.
To choose different edges, close the panel, change the selection, and reopen it.
Turning preview off shows the source while keeping the operation ready to Apply.

Save includes a valid active preview using the same guarded draft-save path as
other modeling operations. A validation or disk-write failure leaves the live
document and history untouched. Undo/redo restores the source or connected quad;
saved files reopen with the connected geometry. Other unfinished drafts and
document dialogs block Apply, and the existing history and agent guards apply
while a modeling preview is active. Rendering and agents read committed geometry.

Native regressions cover command routing, selection validation, disposable
preview, blocked Apply, atomic commit, undo/redo, Save/reopen, and failed candidate
preservation. They do not establish native OS pointer delivery or human workflow
acceptance.
