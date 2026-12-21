# Absolute world grid snapping

Enable **Grid snap** beside **Snap** and **Vertex snap**. In **Snap settings →
World grid snapping (Move)**, choose **Grid step**, in world meters. The grid
origin is always `(0, 0, 0)`. The default step is 1 m, with a supported range
from 0.000001 to 1,000,000 m. These choices persist in device preferences;
see [saved snapping preferences](SNAP_PREFERENCES.md). A drag captures its
settings when it starts; changing them later affects the next drag.

Grid snapping moves the displayed gizmo pivot onto absolute world-grid
coordinates. It supports Move shafts and XY/XZ/YZ planes in every hotkey
profile, both projections, objects, World/Local vertex/edge/face components,
shape targets, and evaluated Auto-key object poses. Numeric transform entry,
Rotate, and Scale keep their existing behavior.

For example, an object starts at `X=0.13`, and its X handle moves by `+0.34`.
With a 0.25 m world-grid step, the raw position `0.47` snaps to `X=0.5`.
The original increment setting would instead quantize the displacement to
`+0.25` and produce `X=0.38`. The two settings are independent.

## Priority and feedback

The priority for each Move update is:

1. An acquired source vertex, when Vertex snap is enabled and finds a target.
2. An acquired source edge, when Edge snap is enabled and finds a target.
3. An available absolute world-grid solution, when Grid snap is enabled.
4. The existing increment displacement, or free movement when Snap is off.

A vertex or edge target can therefore sit between grid points. An unavailable
source-target snapshot does not disable grid snapping. An unavailable grid solution leaves
the exact original increment/free path intact. There is no clamping to a
viewport boundary or silently changing to a different constraint.

A cyan circular crosshair marks the constrained grid destination. Its status
names the world dimensions, signed integer tick coordinates, and step. These
are the dimensions that are on-grid; remaining coordinates continue to follow
the active Move constraint. The yellow vertex witness takes precedence when
a source vertex is acquired. The overlay is transient during the gesture.

## Rotated Local constraints

A rotated world line generally does not pass through a full three-dimensional
lattice point. A rotated plane generally cannot place all three coordinates
on that lattice either. Grid snapping therefore preserves the captured
axis/plane exactly and makes this explicit coordinate choice:

- **Axis:** choose the largest absolute world component of the captured axis
  direction. Snap that absolute coordinate to the nearest step, then solve
  along the same line. Ties in dominant direction choose X, then Y, then Z.
  Exact half-step coordinate rounding goes away from zero.
- **Plane:** choose the world-coordinate pair with the largest absolute
  two-by-two determinant, equivalently omit the largest absolute component
  of the plane normal. Ties in the omitted component choose X, then Y, then
  Z. Find the nearest point in world Euclidean distance whose selected pair
  are integer grid steps. Equal-distance candidates use lexicographically
  smallest signed tick pair, with dimensions ordered X/Y/Z.

The other coordinate(s) may remain off-grid. World axes and World planes
reduce to the familiar one- and two-coordinate absolute grid. The origin and
orientation do not follow an object's rotation, a custom component pivot, or
the current view.

Local axes retain their evaluated rotation and nonuniform scale. The solve
uses their raw world directions, then converts back into authored transform
channel units; normalizing those axes would change the meaning of the numeric
Local channels. Shape editing uses the displayed shape cage's pivot and the
existing shape-target transform command. Auto-key starts at the evaluated
current-frame pose, retains the base transform and other keys, and updates or
inserts the current key through the existing command path.

## Bounded nearest-point solve

The plane search checks nine candidates around the independently rounded
selected-coordinate pair. This is sufficient for the global nearest point
on that constrained pair lattice:

The omitted normal component has the largest magnitude, so expressing the
plane as a graph over the selected pair gives two slopes with absolute values
at most 1. Its world squared-distance metric is `I + w wᵀ`, whose eigenvalues
lie between 1 and 3. Independent rounding leaves coordinate residuals at most
half a step each, giving a candidate at most `1.5 × step²` away. Outside the
3×3 neighborhood, at least one coordinate is at least 1.5 steps away, giving
a distance of at least `2.25 × step²`. Such a candidate cannot improve the
rounded candidate. The nine-candidate search and deterministic tie rule
therefore find a nearest permitted intersection without an unbounded search.

This claim concerns the chosen two-coordinate lattice in the captured plane.
It does not claim a nearest full three-dimensional lattice point or a change
to the plane constraint. Tests compare the bounded result against a wide
brute-force search across oblique and skewed, nonuniformly scaled bases.

## Numerical and gesture guards

The solve uses f64 geometry and returns the existing f32 authored channels.
Input positions, bases, raw deltas, grid step, solve results, and reconstructed
world coordinates must be finite. Singular bases are rejected. Grid indices
are bounded to 2^50 steps to leave exact integer precision for rounding and
neighbor lookup. The f32 result, including addition to the captured initial
numeric draft, must represent each selected grid coordinate within 0.0001 of
one grid step. An inaccurate result reports an unavailable-grid reason rather
than claiming a grid hit. Extreme scene scales or tiny steps can therefore
fall back to increment/free movement.

A constrained destination outside the viewport or camera clip segment is
unavailable. The marker uses the captured camera and viewport. Changing
camera, projection, clipping, viewport rectangle, source project/revision,
selection, frame, mode, or usable handle orientation cancels through the
shared Move gesture path. Escape, focus loss, or a missing pointer also
cancels. Same-source cancellation restores the exact pending numeric draft;
changed source identity discards stale drafts. Existing editor-mode transitions
reset the outgoing editor before viewport dispatch.

Every update uses the original pointer, pivot, and basis rather than prior
preview results. Target collection is unnecessary for the grid itself. A
preview does not mutate the committed document, journal, revision, or history.
A nonzero release produces one existing transform transaction; Undo and Redo
use shared document history. No schema, command, dependency, or persistent
preference was added.

## Accessibility and verification

The checkbox has the accessible name **Enable viewport world grid snapping**,
explicit checked state, Tab/Space operation, and visible keyboard focus. The
step is named **World grid snap step meters** and supports Tab focus and
numeric entry. Settings are disabled during a drag; the captured step is
displayed as a nonfocusable value during that period.

Pure tests cover absolute off-grid origins, scaled Local units, rotated and
skewed planes, dominant-coordinate selection, half-step ties, bounded nearest
lattice results versus brute force, and invalid/overflow/precision cases.
Synthetic egui pointer tests cover all profiles and projections, axes and all
three World planes, World/Local components and shape targets, numeric drafts,
source preservation, captured settings, priority and fallback, evaluated
Auto-key, cancellation, and one-step Undo/Redo. Native
`interaction::smoke_grid_snapping()` exercises the production dispatcher and
painter across all profiles, both projections, axis and planar Move,
candidates, Escape, release, and history; it returns a scene for the native
launcher's save/capture path. Synthetic acceptance does not claim OS pointer
injection or completed manual usability acceptance. Integration results are
reported by the integrating task.
