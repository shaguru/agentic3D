# Circle component selection

Circle selection is a native, session-local viewport gesture for vertex, edge,
and face modes. Press in the viewport, drag to set the brush radius, and
release to commit one selection command. The gesture uses the same optimistic
project/revision/camera/viewport guards as box and lasso selection, so Escape,
focus loss, a concurrent edit, or a changed viewport cancels without touching
the scene or history.

Selection semantics are consistent with the other region tools:

- Replace selects components inside the circle.
- Shift adds components to the current selection.
- Ctrl subtracts components from the current selection.
- Vertex hits use point distance; edge hits use the closest point on the
  projected segment; face hits use the projected face centroid.
- The existing Select through toggle controls occlusion. With it disabled,
  hidden-behind components are filtered by the source BVH.

Object mode continues to use click and box selection because the current scene
selection model stores one active object rather than an object selection set.
The circle API rejects object mode and degenerate/non-finite radii atomically.

Focused coverage lives with the native pointer path in
`crates/ezee-app/src/interaction.rs` and exercises replace/add/subtract,
visible/select-through behavior, vertex/edge/face hit testing, cancellation,
undo/redo, and invalid-radius rejection.
