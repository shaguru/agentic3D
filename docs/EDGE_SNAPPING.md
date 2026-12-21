# Source-edge snapping for native Move handles

Enable **Edge snap** in the viewport toolbar. **Snap settings** controls the
acquisition radius in logical UI pixels: default 12, valid range 2–64. Edge,
vertex, absolute grid, and increment settings are independent and persist with
the application preferences. A gesture captures its settings at the press.

Use an X/Y/Z shaft or an XY/XZ/YZ planar Move handle. Bring the moving gizmo
pivot near a visible source edge and release. The gizmo pivot is the anchor;
the pointer's initial offset from the pivot is preserved. The pointer itself
does not need to touch the edge. The regular Move shortcuts for 3ds Max,
Blender, Maya, and EZEE work in perspective and orthographic views.

The acquisition priority is **vertex → edge → absolute grid → increment/free**.
A vertex hit suppresses edge feedback. An edge hit suppresses grid feedback
and bypasses increment rounding. If the closest edge point is unavailable,
occluded, outside the radius, or incompatible with the active constraint,
the remaining candidates and lower-priority movement paths are considered.
Rotate, Scale, and numeric transform fields keep their existing behavior.

## Closest points and the orange witness

The source edge is a straight segment between canonical source endpoint IDs.
Its projection is clipped against the camera's left/right/top/bottom/near/far
planes before acquisition. A segment can remain usable when one or both
original endpoints are offscreen. Segments behind the camera and segments
that collapse to a screen point cannot supply an edge direction.

The closest point is measured from the **unsnapped moving pivot** to the
clipped segment in screen space. Perspective correction then recovers the
world position and the parameter along the full, original source edge.
A projected midpoint need not be the world midpoint. The parameter always
runs from the lower canonical endpoint ID at 0 to the higher ID at 1,
including when the visible portion is only a clipped subsegment.

The chosen point is projected onto the captured world axis or plane. That
projection uses world Euclidean distance and is converted into the original
authored transform channels. Nonuniformly scaled Local component directions
retain their authored units. Neither the basis nor the origin is recomputed
from previous previews, so repeated pointer samples do not accumulate drift.

The orange feedback shows:

- A ring and short tangent at the acquired point on the source edge.
- A square at the constrained destination of the moving pivot.
- A link between the two positions and the remaining world/screen gap.
- Stable object and canonical endpoint IDs, plus the full-edge parameter.

An edge outside the active axis or plane can leave a nonzero world gap.
Acquisition therefore requires both the raw pivot-to-edge screen distance
and the edge-to-constrained-destination screen distance to fit inside the
radius. The second check rejects misleading perspective matches whose
constrained destination would jump far from the visible source point.

Candidates are ordered by screen distance, then camera depth, object ID,
and canonical edge IDs. The feedback marks only the acquired neighborhood:
it does not highlight a whole edge whose other portions may be occluded.

## Source geometry, visibility, and editing modes

Targets are captured from the committed source cages at gesture start.
Polygon boundary loops supply unique canonical edges; triangulation diagonals
are not targets. Each object uses its evaluated transform at the current
animation frame. Subdivision, bevel, blended shapes, and other evaluated mesh
output do not add or move target vertices.

- Object mode excludes every moving selected object.
- Component modes exclude every edge touching a moving selected vertex.
  Stationary edges on the active object remain eligible; other selected
  objects are excluded.
- World/Local component movement uses the displayed pivot and axes.
- Shape editing moves through the existing shape-target command. The moving
  pivot can come from the displayed shape cage; source snap targets always
  come from the committed basis cages. Other shape targets stay intact.
- Object Auto-key starts at the evaluated displayed transform and updates
  the current transform key through the existing command path. The base
  transform and other keys stay intact.

Hidden objects are excluded. Visibility is tested at the candidate point
against frozen opaque source surfaces with the same animated transforms.
The visibility snapshot includes the original moving source geometry.
Preview motion, evaluated modifier/shape surfaces, material transparency,
and textures are not consulted. This feature provides source-cage snapping;
x-ray and evaluated-surface snapping are future work.

**Current visibility limitation:** if an edge's closest projected point is
occluded, that edge is rejected for this query. The implementation does not
search farther along the same edge for another visible portion inside the
radius. Another eligible edge or a lower-priority movement mode can win.

## Gesture lifetime and bounded fallback

The gesture freezes project UUID, revision, frame, camera matrix and distance,
viewport rectangle, origin, raw world constraint basis, source topology,
visibility, settings, pointer origin, and the initial numeric draft.
Changing the source identity, camera/projection/clipping, or viewport cancels
the captured gesture. Escape, focus loss, missing pointer, tool/mode changes,
and invalid handle orientation use the existing cancellation path.

Same-source cancellation restores the exact pending numeric draft. Changed
project, revision, frame, or selection discards a stale draft. Preview and
queries do not modify the scene, revision, journal, or Undo/Redo history.
A nonzero release creates the existing transform command and one Undo step.

Preflight limits are all-or-none and run before source occlusion construction:

| Resource | Maximum |
| --- | ---: |
| Source objects, including hidden objects | 4,096 |
| Vertices across visible source cages | 100,000 |
| Fan-triangle upper bound across visible source faces | 200,000 |
| Unique polygon-loop edges across visible source cages | 200,000 |
| Nearby candidate segments per query | 4,096 |

Exceeding a limit reports an explicit unavailable status and leaves grid,
increment, or free movement usable. Collection never chooses a partial prefix
of the scene. A query that exceeds the nearby candidate limit likewise fails
as a whole. These ceilings bound work; they are not a promise of constant
latency for every scene. Invalid, singular, or end-on constraints also fall
back without changing numeric values merely because snapping is enabled.

## Verification

Pure tests cover perspective-correct full-edge parameters, frustum crossing,
offscreen and behind-camera endpoints, collapsed projections, scaled and
oblique authored channels, constrained witness gaps, deterministic ordering,
animated source endpoints, source-only IDs, moving-selection exclusions,
frozen occlusion, hidden state, all-or-none collection/query budgets, stale
source/frame/camera/viewport checks, and source/history preservation.

Production egui tests cover all four hotkey profiles, both projections,
axis and all three planes, repeated pointer samples, vertex/edge/grid/increment
priority, World/Local vertex/edge/face editing, shape targets, evaluated
Auto-key, captured settings, exact cancellation, and one-step Undo/Redo.

`interaction::smoke_edge_snapping()` drives real egui key/pointer dispatch and
the production painter across all profiles, both projections, and axis/XZ
movement. It acquires the interior of a long source edge at parameter 0.5,
checks preview purity and the command candidate, restores the draft on Escape,
commits one transaction, and verifies Undo/Redo. The last replayable scene
contains object 2's canonical source edge 1–3 and moving object 1 at
`[2.5, -0.27, 1.82]`. The native flag is `--smoke-edge-snapping`.

These are synthetic egui acceptance checks. Physical mouse usability remains
a separate manual acceptance step. The integrating task reports the final
compiled build and test results.
