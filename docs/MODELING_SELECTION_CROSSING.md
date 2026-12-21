# Window and crossing selection

Box selection has a session-local **Crossing selection** preference. With the
preference off, edges and face boundaries must fit completely inside the box.
With it on, the rectangle selects source components that it touches:

- Vertices are selected when their projected point lies inside the rectangle.
- Edges are selected when their projected segment intersects the rectangle,
  including a boundary touch or a segment whose two endpoints lie outside.
- Faces are selected when their projected polygon overlaps the rectangle.
  This includes partial boundary intersections and a rectangle wholly inside
  a face, without requiring that the face center be inside the rectangle.

The gesture targets the active object's source cage in vertex, edge, or face
mode. Replace, Shift-add, Ctrl-subtract, and Select through use the same
selection policy as the other region tools. Visible-only filtering continues
to test source vertices, edge midpoints, and face centers against the current
source occlusion data. Boundary inclusion is deterministic.

The pointer path is a disposable preview. Releasing the primary button commits
at most one selection command and one undo step. Escape, focus loss, a changed
camera/viewport/preview, a changed document/project/mode, or a change to Select
through or Crossing selection cancels the pending rectangle. Click, lasso,
circle, and paint behavior is unchanged. Object-mode box selection now updates
the persisted multi-object set; the frontmost selected object remains active.

## Native integration

`interaction::BoxSelection.crossing` is a public boolean preference with a
default of `false`. The existing `interaction::selection_box` entry point
captures the value at drag start and dispatches crossing geometry at release;
no extra gesture handler is needed. The native UI should expose an accessible
checkbox that sets this value and identify the rectangle as **Crossing** or
**Window** while previewing. `crossing_selection_command` is the corresponding
component-only geometry helper.

Focused tests in `interaction.rs` cover inclusive/intersection geometry,
vertex/edge/face rules, visible/select-through filtering, replace/add/subtract,
no-op detection, one-command undo/redo across Max/Blender/Maya/EZEE profiles,
and cancellation when the preference changes during a gesture.
