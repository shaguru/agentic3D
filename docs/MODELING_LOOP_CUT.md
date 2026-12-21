# Loop cut contract

Loop cuts follow an explicit source edge through connected quads. Single-cut
position and multiple evenly spaced cuts share the same topology traversal,
native preview/Apply/Cancel behavior, CLI, Python SDK, and MCP command engine.

## User workflow

1. Enter Edge mode. The initial presets use `2` in 3ds Max and Blender and
   `F10` in Maya.
2. Click one visible edge. EZEE stores its two endpoint component IDs, not its
   position in a face or edge array. Shift-click can keep several edges
   selected, but the operation requires one seed edge.
3. Choose **Insert loop…** or `Ctrl+R` to open the Operation panel. With
   **Cuts** set to `1`, adjust **Position** from `0.01` to `0.99`. With **Cuts**
   set to `2`–`64`, use **Slide** from `-0.99` to `0.99`, or switch to **Distance
   offset** and enter signed meters. Zero slide/offset leaves evenly spaced
   cuts centered; positive values move the group toward the higher-ID seed
   endpoint. Distance offset is measured on the source edge and is converted
   across a strip whose crossed edges have different lengths.
4. Inspect the disposable preview, then choose **Apply** to commit one undo
   step. **Cancel / Close** or Escape discards the candidate. The cut follows
   opposite edges through quads, ending at a boundary or closing a ring.

### Place and slide in the viewport

With no single edge selected, **Insert loop…** / `Ctrl+R` starts viewport
placement and enters Edge mode. With one selected edge, it retains the numeric
workflow above. The Operation panel's **Place in viewport** button starts
placement at any time, using the current Cuts and Position/Slide values.

1. Hover a visible source edge to preview its quad strip or ring. The seed
   edge is highlighted in gold; picking uses committed source IDs, never the
   disposable cut. Moving away clears an unchosen hover preview.
2. Click once to choose that seed. Move the pointer along its projected
   direction to adjust Position for one cut, or the normalized group Slide
   for multiple cuts. With **Distance offset** enabled, this adjusts **Offset
   (m, local)** instead, for one or multiple cuts. Moving toward the higher-ID
   endpoint increases the value. Perspective correction keeps the numeric
   value in source-edge space.
3. Adjust the numeric controls whenever needed. Moving over the panel pauses
   pointer sliding, and returning to the viewport resumes without a jump.
4. Click again, press Enter while a text field is not being edited, or choose
   **Apply** to commit the exact candidate as one undo step. **Save** includes
   a chosen preview when viewport preview is enabled. Unchosen hover candidates
   remain transient and are never saved as geometry.

Escape, right-click, Close, a tool/mode change, focus loss, or a changed
project/revision/frame/camera/viewport cancels placement without reserving IDs
or changing selection/history. Navigation gestures with Alt do not choose or
confirm a seed; an actual view change cancels the gesture. This guards a chosen
seed against a stale viewport. The numeric-only workflow still permits
orbit/pan/zoom while the Operation panel is open. Use **Use selected edge /
numeric input** to return to it.

Invalid quad paths or modifier failures show the same validation error as
numeric preview/Apply and leave the source unchanged. Placement supports the
same visible-edge picking as Edge mode; it does not pick hidden or occluded
edges, and it does not slide edges that were already committed.

Each crossed edge receives one vertex per cut; each retired quad becomes
`cuts + 1` winding-preserving child quads. Every new connecting edge becomes
selected. Position starts at the lower endpoint component ID of the seed and
propagates across the strip, so reversed endpoint input and arbitrary vertex
ID ordering produce the same result. A non-quad, invalid parameter, missing
edge, conflicting path, exhausted allocator, or invalid output rejects the
complete operation without changing geometry, selection, IDs, or history.

## Agent contract

Discover edges before an edit:

```python
object_id = app.create_cube("Loop demo")
edges = app.edges(object_id)
seed = edges[0]["edge"]
change = app.loop_cut(object_id, seed, position=0.35)
```

Use a fresh seed for a multiple-cut operation:

```python
cube = app.create_cube("Multiple loops")
change = cube.loop_cut_multiple({"from": 1, "to": 2}, count=4, slide=0.25)
```

For an absolute offset in object-local meters, use the additive offset command:

```python
change = cube.loop_cut_offset({"from": 1, "to": 2}, count=4, offset=0.15)
```

`Client.loop_cut_multiple`, `ObjectHandle.loop_cut_multiple`, the generated
`app.commands.mesh_loop_cut_multiple`, and their asynchronous facades call
`mesh.loop_cut_multiple`. The command accepts `count` in `[1, 64]` and finite
`slide` in `[-0.99, 0.99]`. Cut `i` (zero-based) has seed-edge fraction
`(i + 1 + slide) / (count + 1)`. All fractions must remain inside
`[0.00001, 0.99999]`; the resulting geometry must also pass mesh validation.
`count=1` uses fraction `(1 + slide) / 2` and produces exactly the same IDs,
geometry, and result as the existing single-cut command at that position.

`Client.loop_cut_offset`, `ObjectHandle.loop_cut_offset`,
`app.commands.mesh_loop_cut_offset`, and their async facades call
`mesh.loop_cut_offset`. It accepts `count` in `[1, 64]` and a finite signed
`offset` in object-local meters. For cut `i`, the seed-edge fraction is
`(i + 1) / (count + 1) + offset / seed_edge_length`; each crossed edge uses the
same physical offset divided by its own length. The seed's lower-to-higher ID
direction defines the sign. Every resulting fraction must remain in
`[0.00001, 0.99999]`; boundary overflow rejects the whole operation atomically.
Zero offset is exactly equivalent to `mesh.loop_cut_multiple(..., slide=0)`.
Switching the native Distance offset mode retains the previous normalized
Position/Slide values; **Reset values** restores one centered cut, normalized
mode, and zero offset.

```json
{
  "command": "mesh.loop_cut_multiple",
  "args": {
    "object_id": 1,
    "edge": {"from": 1, "to": 2},
    "count": 4,
    "slide": 0.25
  }
}
```

```json
{
  "command": "mesh.loop_cut_offset",
  "args": {
    "object_id": 1,
    "edge": {"from": 1, "to": 2},
    "count": 4,
    "offset": 0.15
  }
}
```

The command accepts position in `[0.00001, 0.99999]`; the initial UI uses
`[0.01, 0.99]`. The command name is `mesh.loop_cut`:

```json
{
  "command": "mesh.loop_cut",
  "args": {
    "object_id": 1,
    "edge": {"from": 1, "to": 2},
    "position": 0.35
  }
}
```

Results include:

- `split_edges`: for one cut, each original edge, inserted vertex, and its two
  replacement references;
- `edge_chains`: for multiple cuts, each original edge, all inserted `vertices`,
  and all final `replacements`. The vertices and segments run from the source
  edge's lower-ID endpoint to its higher-ID endpoint. This optional field is
  absent for single cuts; no intermediate or retired generated IDs appear;
- `selected_edges`: every new connecting edge from every inserted ring;
- `created_vertices`, `created_faces`, and `removed_faces`;
- `face_remap`: each retired face ID mapped directly to its final child faces.

Rediscover edges after the operation. Crossed edges are retired and their
replacement endpoint pairs have new component IDs. The project UUID and
expected revision are still required for a write through JSON-RPC or MCP.
`dry_run` returns the same topology result without committing it.

## Deliberate limits

The Operation panel previews numeric position, cut count, group slide, and
absolute distance offset against a disposable validated scene before Apply.
Viewport placement adds hover, click-to-choose, pre-commit sliding,
click/Enter confirmation, and safe cancellation. Sliding existing edges is the
separate [edge slide contract](MODELING_EDGE_SLIDE.md); interactive boundary
constraints remain open. Shape keys block topology
changes. UV corners and material slots propagate to every child face; stale
corner normals are cleared, matching existing source topology edits.

One adjacency traversal discovers the strip. Construction allocates
`cuts × crossed_edges` vertices and `(cuts + 1) × crossed_faces` final faces;
UV inheritance, full mesh validation, and modifier-stack validation remain
part of the operation. A failed last cut cannot leave an earlier ring
committed. Single and multiple cuts use the same source schema; no project
migration is required.

## Evidence

`crates/ezee-core/tests/loop_cut.rs` covers closed cube rings, open strips,
boundary seeds, reversed endpoints, repeated perpendicular cuts, invalid paths,
allocator exhaustion, atomic batches, history, persistence, migration, and RPC,
plus 1–64 cuts, normalized slide, source-to-final chains, UV/material
preservation, dry-run/preview agreement, and journal replay.
Native picker and keymap tests cover screen selection and preset bindings.
`crates/ezee-app/src/loop_cut_interaction.rs` exercises raw egui key/pointer
events for all four profiles, source/journal immutability before confirmation,
one-step undo/redo, single/multiple cuts, typed-value preservation, perspective
and orthographic sliding, Alt navigation, and stale/cancellation guards.
`ezee-app --smoke <capture.png> --smoke-loop-hover` also runs the production
pointer dispatcher through hover/choose/Enter, verifies transient-versus-chosen
dirty state, failed-save recovery, exact Apply/Undo/Redo and Save/reopen, then
freezes the chosen candidate during native startup for a stable capture.
`python/tests/test_loop_cut_multiple.py` and `python/tests/test_loop_cut_offset.py`
check synchronous/asynchronous object handles, generated methods, CLI and MCP
digest parity, rendering, and failed
commands against real processes. `examples/loop_cuts_model.py` generates a
source fixture, result, replay journal/base, and CPU render. Portable packages
include **START_LOOP_DEMO.cmd**, `samples/loop-cuts-source.ezee`, and
`samples/loop-cuts.ezee`. The original native smoke artifact is
`artifacts/native-smoke-loop.png`.

For a saved/replayed absolute-offset example, run:

```powershell
python examples/loop_cuts_model.py --binary target/release/ezee.exe --offset 0.15 --output artifacts/loop-offset-model.ezee
```

![Native loop-cut development view](images/loop-cut.png)

![Absolute-distance loop-cut preview](images/loop-offset.png)
