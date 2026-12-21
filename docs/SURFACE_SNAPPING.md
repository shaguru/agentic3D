# Surface snapping

## Human workflow

Open the viewport Snap settings and enable **Surface snap**. Select an object
or source components, choose Move, then drag an axis or plane handle toward
a visible face interior. A witness ring marks the acquired face point; the
constraint marker and gap line show the position permitted by the handle.
The move respects that axis or plane, so a constrained pivot can retain a
world-space gap from a face that overlaps it on screen.

Surface acquisition is optional and defaults off. Its radius is configurable
from 2 to 64 pixels, defaults to 12, and is saved with device snap preferences.
Priority is vertex, edge, surface, world grid, then increments/free movement.
Settings and targets are captured when the drag starts. Escape or focus loss
cancels the gesture; a valid release produces one undoable edit. Exact numeric
entry retains its existing behavior. The same Move controls support the Max,
Blender, Maya and EZEE profiles.

Targets are committed source cages at the current frame. Surface snapping
does not acquire evaluated modifier output or add a persistent constraint to
the project. Move uses the same command, history and agent APIs after snapping.

## Target and witness contract

`SurfaceSnapSession` is the source-cage target provider for constrained Move.
It uses the same `VertexSnapInput`, `Constraint`, camera clipping, and source
occlusion path as vertex and edge snapping. The session captures the project
UUID, committed revision, current frame, camera matrix, viewport rectangle,
constraint, and radius; `matches` rejects stale sessions before a gesture query.

Each visible source face is fan-triangulated with a stable `(object, face,
triangle_index, triangle_vertices)` identity. Homogeneous clipping accepts a
triangle crossing the near or side planes and rejects triangles fully outside
the frustum. Query points use the closest projected triangle location. World
position and source barycentric coordinates are perspective-corrected with the
clipped vertices' reciprocal `w`, so the witness remains valid in perspective
and orthographic views.

Targets on selected moving objects are excluded. In component modes, any source
triangle incident to a selected moving vertex is excluded. Hidden objects,
behind-camera points, and source-occluded points are rejected. Candidates are
ordered by pixel distance, camera depth, object ID, face ID, and fan index.

Capture is bounded by the shared source object/vertex/triangle limits. A query
that exceeds the nearby candidate budget returns `Unavailable` for the whole
query rather than truncating to a biased prefix. `SurfaceSnapFeedback` exposes
`status` for the toolbar and `paint` for the viewport witness ring, gap line,
and constrained-position marker. The query returns constraint channels in the
same shape as `EdgeSnapSession`, ready for Move command integration.

The native `--smoke-surface-snapping` workflow exercises four profiles,
perspective/orthographic views, axis/plane dragging, face-interior acquisition,
source preservation, cancellation, commit, undo and redo. It writes the usual
PNG/project capture and a `.surface-snap.json` report. Controller and
target-provider tests also cover clipping, exclusions, occlusion, stale views
and all-or-nothing capture/query budgets. These workflows use synthetic egui
events in the production controller; real Windows input and expert modeling
acceptance remain separate release work.
