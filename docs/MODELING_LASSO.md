# Lasso component selection

Choose **Lasso select** in the viewport tools or action palette while in Vertex,
Edge, or Face mode. Press and drag the primary mouse button to draw an outline,
then release to close it and select the enclosed source components of the
active object.

- An ordinary drag replaces the selection.
- **Shift** adds the hits to the existing selection.
- **Ctrl** removes the hits from the existing selection; Ctrl takes precedence
  if Shift is also held.
- **Select through** includes components behind source surfaces. With it off,
  lasso uses the same source-surface visibility test as box selection: vertex
  positions, edge midpoints, and face centers determine occlusion. Other
  visible objects can block the active object's components.

Vertices need their projected point inside or on the outline. Edges need their
entire projected segment inside; faces need every projected boundary segment
inside. This matters for concave outlines: two enclosed endpoints do not select
an edge that crosses outside the lasso between them. Hidden objects and
components outside the camera clipping range are excluded.

The outline must describe one simple polygon with at least three distinct
points and a visible area. Consecutive duplicate samples and an explicitly
repeated closing point are normalized. A self-intersection, repeated interior
point, or degenerate line is ignored with a status message and creates no undo
step. The preview shows the closing line before release. Samples are spaced by
at least two screen points; very long strokes are decimated to keep gesture
memory bounded.

The scene is unchanged while drawing. Release produces one existing
`mesh.select_vertices`, `mesh.select_edges`, or `mesh.select_faces` command, so
Undo, Redo, save/reopen, inspection, and command-log replay use the normal shared
selection contract. Repeating an additive selection that changes nothing does
not create another command, revision, or undo step. There is no separate lasso
scene schema or persisted screen-coordinate data.

Escape, focus loss, a changed scene revision or project, a different component
mode, camera or viewport changes, a changed source transform preview, a tool
switch, or changing Select through cancels the current stroke. Navigation is
paused while a stroke is active. Pending modeling drafts and document dialogs
block selection through the normal editor guard.

Object mode still has a single active object. Its box gesture can choose one
frontmost object whose projected bounds contain the rectangle center, but it
does not provide multi-object lasso/box selection. Circle, paint,
shortest-path, and crossing selection remain separate roadmap work.

`crates/ezee-app/src/interaction.rs` contains focused geometry tests and real
egui pointer-event tests for all four input profiles, all component modes,
visibility, combining selections, invalid paths, cancellation, and undo/redo.
