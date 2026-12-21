# Bridge edge loops

`mesh.bridge_edge_loops` joins two complete, disjoint boundary loops on one
object. It is a topology command, so it is one undoable transaction and uses
the same project/revision guards, dry-run behavior, save/reopen, and command
journal replay as the other modeling commands.

The command accepts explicit canonical source edges. Every selected edge must
be a boundary edge, and the selection must contain exactly two closed loops.
The loops may have different vertex counts. The command preserves the original
vertices/faces, UVs, material slots, modifiers, and selection sets; it creates
new bridge vertices only for intermediate spans and selects the new faces.

```json
{
  "command": "mesh.bridge_edge_loops",
  "args": {
    "object_id": 1,
    "edges": [
      {"from": 1, "to": 2},
      {"from": 2, "to": 3},
      {"from": 3, "to": 4},
      {"from": 1, "to": 4},
      {"from": 5, "to": 6},
      {"from": 6, "to": 7},
      {"from": 7, "to": 8},
      {"from": 5, "to": 8}
    ],
    "spans": 3,
    "twist": 1,
    "taper": 1.2
  }
}
```

This example uses a cube after deleting its four side faces (11–14), leaving
two cap polygons and eight boundary edges. `examples/bridge.json` is the full
executable sequence for a new cube scene.

Run `python examples/bridge_model.py --binary target/release/ezee.exe` with
`PYTHONPATH=python` to save the two-cap source, bridged project, and PNG render.
Portable builds include `START_BRIDGE_DEMO.cmd` and both sample projects.

`spans` is 1–64 and counts the strips between the two boundaries. `twist` is
an integer vertex-step offset applied after the shortest deterministic loop
alignment. `taper` is 0.01–10; 1 is straight, and values other than 1 scale
the intermediate rings while leaving the boundary loops fixed. Collapsed or
folded patches, duplicate edges, non-boundary edges, branch selections, and
incomplete loops fail atomically with no content, history, or allocator change.
The selection is bounded to 6–2048 edges. Taper requires at least two spans to
affect geometry. Source corner normals are cleared after joining so the
connected surface can be reshaded; a Weighted Normal modifier can regenerate
them. Existing UV corners remain intact. If any UV0 exists on the source,
new faces receive a normalized strip (U around the loops, V along the spans),
with an explicit seam at U=0/1. New faces inherit the first loop's incident
material slot at the corresponding U segment.

## Native workflow

In Edge mode, select the two boundary loops and choose **Bridge edge loops…**
from Properties, F3, or the viewport context menu. The operation panel previews
the result while spans, twist, and taper are edited. Apply commits the bridge;
Cancel/Escape removes only the preview. **Select all boundary edges** is a
convenience for an open object. The native panel also exposes **Weld by
distance…** in Vertex mode for the existing `mesh.merge_vertices` command.
All presets use editable EZEE convenience bindings: **Ctrl+Shift+B** for
Bridge and **Ctrl+Shift+M** for Weld in component mode.

## Agent workflow

Python provides `Client.bridge_edge_loops(...)` and
`ObjectHandle.bridge_edge_loops(...)`. Agents should query `app.edges(object)`
and pass only entries whose `faces` list has length one. The result is the
standard topology-change data with created face/vertex IDs and selected faces.
The generated method returns the complete `TopologyChanged` data envelope.
Use `dry_run=True` through `app.batch` to validate a candidate without
changing the revision.

Planar convex patches stay quads; warped or concave patches are triangulated
only when a valid diagonal exists. Unequal counts use deterministic triangle
and quad strips. This operation validates local patches and manifold topology;
it does not detect intersections with distant source geometry. Objects with
shape keys reject topology edits. Both viewport and render modifier stacks are
validated before commit. Evaluated-input bridging, interactive edge slide,
and automated individual-loop selection remain separate roadmap work.

Evidence: `crates/ezee-core/tests/bridge.rs`, operation-panel tests,
`python/tests/test_bridge.py` (including identical CLI/Python/MCP digests),
`python/tests/test_registry.py`, and the generated command reference.
