# Vertex snapping for native Move handles

Enable **Vertex snap** beside the viewport's existing **Snap** checkbox. Choose
**Snap settings → Vertex snapping (Move) → Radius** to set the acquisition
radius, from 2 to 64 logical UI pixels; its default is 12. The two checkboxes
are independent. Settings persist in [device preferences](SNAP_PREFERENCES.md),
and a drag captures them when it starts.

Use an X/Y/Z shaft or an XY/XZ/YZ planar Move handle. Bring the moving gizmo
pivot near a visible source vertex, then release to apply the transform. The
gizmo pivot is the anchor: this feature does not choose an arbitrary moving
vertex or change the component editor's pivot. The pointer's initial offset
from the pivot is preserved. The cursor itself need not touch the target.

The normal Move shortcut for 3ds Max, Blender, Maya, and EZEE still applies.
Perspective and orthographic views share the same behavior. Vertex snapping
applies to Move handles; Rotate, Scale, and numeric transform fields retain
their existing behavior.

For a visible practice target, run **START_VERTEX_SNAPPING_DEMO.cmd** in the
portable build. Select **Move**, enable **Vertex snap**, and drag the blue
cube's X shaft toward the orange cube's near corner at **(3, 0, 0)** (object 2,
source vertex 1). The sample starts with both cubes separated. Regenerate it
with `examples/vertex_snapping_demo.py`; the dedicated native smoke below
verifies actual pointer dispatch independently of the sample generator.

## Constraints and the yellow witness

Acquiring a vertex preserves the handle's axis or plane constraint. An axis
uses the closest point on its captured world line; a plane uses the closest
point on its captured world plane. World distance determines that projection,
and the result is converted back into the original authored transform units.
Nonuniformly scaled Local component axes therefore keep their own units.

The display shows:

- A yellow ring around the acquired source vertex.
- A yellow square at the constrained destination of the moving pivot.
- A line between them when the axis or plane leaves a remaining gap.
- A status string naming the stable object/vertex IDs and the remaining world
  and screen distance.

A source vertex outside an axis or plane does not imply full vertex
coincidence. Both the vertex's distance from the unsnapped moving pivot in
screen space and its distance from the constrained destination in screen
space must fit inside the radius. This second check prevents a perspective
target near the cursor from snapping to a distant constrained destination.
The world gap may remain nonzero even when the screen gap is very small.

Candidate order is deterministic: screen distance from the unsnapped pivot,
then camera depth, object ID, and vertex ID. A selected candidate takes
precedence over increment snapping. With no candidate, a disabled vertex
toggle, or an unavailable target snapshot, Move tries enabled
[edge snapping](EDGE_SNAPPING.md), then [grid snapping](GRID_SNAPPING.md), then
the existing free/increment path. The original numeric values are never rounded merely
because vertex snapping is enabled.

## Source targets, animation, and editing modes

The target snapshot is captured once at gesture start from the committed
source document. Source vertices use each object's evaluated transform at the
current animation frame. Their stable IDs remain source IDs; subdivision,
bevel, shape blends, and other evaluated mesh output do not create snap
targets.

- Object mode excludes every selected object, including the active object.
- Vertex, edge, and face modes exclude the vertices belonging to the moving
  component selection. Stationary, unselected vertices on the active object
  may be targets. Other selected objects are excluded.
- Component World/Local movement uses the displayed component pivot and axes.
- Shape-target editing uses the displayed shape cage for the moving pivot,
  but targets always come from the committed source cages. Applying the drag
  uses the existing shape-target command, preserving the basis and other
  shape targets.
- Object Auto-key starts at the displayed evaluated transform and updates or
  inserts the current transform key through the existing command path. Base
  transforms and other keys remain intact.

Hidden objects, vertices outside the viewport or clip segment, and vertices
occluded by opaque source surfaces are excluded. Source surfaces use animated
object transforms and are frozen at the same press as the target list. This
is a source-cage visibility policy: evaluated modifier/shape surfaces,
material transparency, textures, and later preview motion are not consulted.
It does not provide x-ray, evaluated-surface, or transparent-surface snapping.

## Captured gesture and safe fallback

The gesture captures project UUID, source revision, frame, camera/projection,
viewport rectangle, source targets, raw world axis/plane basis, pointer origin,
and initial numeric draft. Updates query that snapshot rather than previous
preview results. Repeated pointer samples therefore do not accumulate drift.

Escape, focus loss, tool or mode changes, missing pointer, invalid orientation,
or a changed source identity cancels through the existing transform gesture
path. A vertex-enabled gesture also cancels when the camera, projection,
clipping, or viewport rectangle changes. Same-source cancellation restores
the exact pending numeric draft; a changed project, revision, selection, or
frame discards a stale draft. Application mode transitions reset the outgoing
editor before viewport dispatch, as described in
[Planar Move handles](TRANSFORM_PLANAR_HANDLES.md).

Source collection has explicit, all-or-none ceilings:

| Resource | Maximum per gesture |
| --- | ---: |
| Source objects, including hidden objects | 4,096 |
| Source vertices on visible objects | 100,000 |
| Fan-triangle upper bound for visible source faces | 200,000 |

These are collection/occlusion limits, not a promise of scene-independent
latency. Preflight checks happen before building the source occlusion
structure. Exceeding any limit disables vertex acquisition for that gesture
with an explicit status reason. The implementation does not silently choose
a partial set of objects or vertices. Free/increment movement remains usable.
Invalid or end-on captured bases similarly report unavailable snapping and
retain the existing movement path. Candidate scans are bounded by the
captured source vertex limit.

Preview, target collection, and queries do not mutate the source document,
revision, journal, or Undo/Redo history. A nonzero release produces the existing
object/component/shape transform command and one Undo step. No document
schema, protocol command, runtime dependency, or persistent preference was
added.

## Keyboard accessibility

**Vertex snap** has the accessible name **Enable viewport vertex snapping**,
an explicit checkbox state, normal Tab/Space behavior, and a visible focus
outline. **Snap settings** opens from the keyboard. Its radius has the
accessible name **Vertex snap radius pixels** and supports Tab focus and
numeric keyboard editing. Controls are disabled while the current gesture
owns its captured settings; the radius displays a nonfocusable value during
that period.

## Verification and native smoke

Pure tests cover closest-point geometry and scaled/oblique bases, invalid and
singular constraints, independent acquisition/witness radii, perspective
rejection, deterministic ranking, animated/transformed source poses,
moving-selection exclusions, source-only IDs under subdivision/shape output,
opaque occlusion, hidden/clipped objects, all-or-none budgets, scene/camera/
viewport freshness, and source/journal/history preservation.

Real egui pointer/key/focus tests exercise all four profiles, both projections,
axis and all three planes, repeated samples, increment fallback/override,
captured settings, World/Local vertex/edge/face editing with rotated and scaled
objects, shape targets, evaluated Auto-key, exact cancellation, stale source
guards, and single-step Undo/Redo. Existing handle-priority, center-picking,
and Alt-navigation tests remain applicable to the shared gesture path.

`interaction::smoke_vertex_snapping()` drives the production pointer dispatcher
and painter through all profiles, both projections, and axis/planar movement.
It verifies witness IDs, command candidates, untouched source/journal/history,
Escape restoration, release, Undo, and Redo, then returns the last scene for
the native launcher's save/capture path. The packaged launcher uses
`--smoke-vertex-snapping`.

This is synthetic egui event acceptance. It does not claim physical OS mouse
injection or completed manual usability acceptance. Final build/test results
are reported by the integrating task.
