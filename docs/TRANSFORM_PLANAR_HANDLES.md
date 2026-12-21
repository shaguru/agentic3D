# Planar Move handles

The native Move gizmo offers XY, XZ, and YZ handles beside its existing X, Y,
and Z shafts. Drag the interior of a labelled quad to change its two named
translation channels together. The remaining translation channel, rotation,
and scale keep their exact values. Release applies one command and creates
one Undo step; Undo and Redo use the same shared document history as numeric
transforms and agent commands.

## Where they work

- Objects use the existing World translation channels.
- Vertex, edge, and face selections use the component transform editor's
  World or Local coordinate space and its selected-component pivot.
- Shape-target component editing uses the same handles and commits through
  `animation.transform_shape_key`, preserving the basis and other targets.
- Auto-key object editing starts at the evaluated transform at the current
  frame and adds or updates one transform key, preserving the base transform
  and other keyframes.
- 3ds Max, Blender, Maya, and EZEE keymap profiles share these pointer tools.
  Their current Move shortcuts and navigation mappings remain applicable.
- Perspective and orthographic views share the same gesture contract.

Rotate and Scale continue to show axis handles. Planar handles add no new
document command, dependency, file schema, or persistent preference.

## Picking and feedback

The quads sit 18–40 screen points along each of their two projected shafts.
Labels identify the plane; its color follows the omitted normal channel:
XY is blue, XZ is green, and YZ is red. Hover highlights the same geometry used
for picking. Quads draw behind the shafts.

Shafts and tips win if their hit regions overlap a quad. A plane captures only
its interior. The central picking area remains free, and a click on a handle
does not select the geometry behind it. Alt-modified drags remain available
to the active navigation mapping; they do not start a transform.

An end-on or poorly conditioned plane is hidden and cannot capture a drag.
Orbit the view until the desired plane opens up. This avoids a tiny pointer
motion producing an unexpectedly large channel change.

## Pointer-to-channel mapping

At press, the gesture captures the projected two-by-two basis of one unit in
each authored translation channel, the pointer origin, and the original
transform draft. Each update solves that fixed basis against displacement
from the original pointer position. The calculation does not accumulate
previous preview updates or derive its basis from the moving gizmo.

Local component axes include the evaluated object's rotation and scale.
Consequently a scaled Local channel retains its own numeric units rather
than being treated as a normalized World direction. Basis inversion uses
double precision; the final finite channel deltas feed the existing f32
transform command.

The visibility/stability policy requires all of the following:

- Each projected unit axis has squared length at least 1 screen point².
- Absolute determinant divided by the two axis lengths is at least 0.2.
- The smallest squared singular value is at least 0.25.
- The ratio of smallest to largest squared singular value is at least 0.0064,
  limiting the condition number to 12.5.
- Quad corners are finite, stay outside the 14-point center exclusion, and
  its center is at least 12 points from either constituent shaft's hit shape.

The existing axis visibility thresholds also apply. The painter, hit tester,
and drag starter all consume the same expanded handle list.

## Snapping and drafts

Increment snapping quantizes each of the two displacement channels
independently using the Move increment captured when the drag starts. It adds
those deltas to the exact initial values. An initial value such as 0.13 is not
rounded to the global grid. Changing snap settings during a gesture does not
change the captured increments or pointer origin.

For example, starting with `[0.13, -0.27, 0.39]`, an XZ drag of
`[+0.34, -0.46]` with a 0.25 increment previews
`[0.38, -0.27, -0.11]`. Repeated events at the same pointer position keep the
same result.

Escape, focus loss, a disappearing pointer, tool/mode changes, unavailable
handle orientation, or a zero-net release cancels the gesture. If the source
project, revision, full selection, selected-object list, and frame still
match, cancellation restores the exact pending numeric draft. If any of
those source anchors changed, the stale draft is discarded instead of being
restored onto a different editing context. A release after cancellation does
not commit the canceled transform.

The application's existing selection-mode transition resets that mode's
transform editor before viewport input runs. Switching Object/Vertex/Edge/Face
therefore ends the gesture and clears the outgoing editor draft; it does not
carry an object draft into the component editor or vice versa. The exact
initial-draft restoration described above applies when cancellation returns
to the same transform editor.

Preview does not mutate the source scene, command journal, revision, or Undo
history. A nonzero release alone produces the existing object/component/
shape-target transform command.

## Verification

Synthetic tests send real egui pointer/key/focus events through
`transform_drag` and the normal shared-command commit paths. Coverage includes
all four keymaps, both projections and multiple view orientations, all three
planes, World/Local vertex/edge/face operations with nonuniform scale,
independent snap deltas, repeated samples, exact draft cancellation, stale
source guards, shape targets, Auto-key, hit priority, center picking,
Alt-navigation, and one-step Undo/Redo.

`interaction::smoke_planar_handles()` additionally paints and exercises a
native object XZ gesture with snapping, candidate evaluation, source/journal/
history preservation, Escape restoration, release, and Undo/Redo. It returns
the resulting scene for the application's native smoke launcher to display
and save. This is synthetic egui pointer acceptance; it does not claim
physical OS mouse injection or manual usability acceptance.
