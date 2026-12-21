# Viewport interaction contract

The native editor uses the same scene commands and history as Python and MCP.
`crates/ezee-app/src/interaction.rs` translates egui pointer/key state into
selection commands, transform previews/commits, and camera navigation. It has no
GPU dependency, so tests can send real egui input events through the production
handler without constructing a renderer.

## Selection

**Box select** (`B`) draws a window rectangle in component mode. **Lasso
select** (`Shift+B`) draws a freehand polygon. Both replace the active object's
vertex/edge/face selection on release; Shift adds, Ctrl subtracts, and Escape
cancels. Select through includes occluded components. Visible-only selection
uses source-cage occlusion at vertices, edge midpoints, and face centers.
Lasso edges and face boundaries must fit completely inside the polygon, even
when it is concave. Navigation is held during an active gesture. Focus loss,
tool/mode/document/camera/viewport changes cancel without an undo entry. See
[Component selection](MODELING_SELECTION.md) for scope and agent equivalents.

- A plain click replaces object or component selection. A plain empty-space
  click clears it.
- Shift-click toggles a vertex, edge, or face within the active object.
  Shift-clicking empty space preserves the complete selection and revision.
- Component selection is scoped to one active object. Picking a component in
  another object starts a new component selection there; multi-object component
  selection is not implemented.
- In Object mode, a Select or Box-select drag uses evaluated object bounds in
  screen space. The rectangle center must be inside an object's projected
  bounds; the nearest enclosed object is selected, with object ID as the stable
  tie-breaker. An empty replace rectangle clears the active object, while an
  empty Shift/Ctrl rectangle is a no-op. This is a single-active-object gesture
  until the scene selection model supports an object set.
- Vertex markers and component picks use the editable source cage. Object picks
  use viewport-evaluated geometry. Occluded source vertices and edges are excluded.
- A pending numeric transform overrides that object's displayed pose for
  rendering, picking, markers, and framing. Clicking another selection discards
  the preview under the existing native draft policy; picking does not commit it.
- Alt-primary gestures are reserved for navigation and cannot issue a selection
  command. The gizmo center has a free selection area; usable shafts and tips
  capture transforms instead of selecting the surface behind them.

## Transform gestures

Move, Rotate, and Scale use axis handles. Object mode uses world axes. In
Vertex, Edge, and Face modes the same tools edit the selected source cage;
the Properties panel and status bar expose Local or World component space.
Move follows the projected axis, Rotate adjusts one intrinsic XYZ Euler channel,
and Scale adjusts one positive scale channel. Scale clamps at 0.01 during a
drag. Component gizmos use the center of the unique selected vertices, or an
explicit custom pivot. The validated preview supplies geometry for rendering,
markers, picking, and framing. Rotation rings, snapping, and general object
pivot/orientation editing remain planned.

A gesture records the original transform, any pre-existing numeric preview,
selected object, tool, project UUID, and revision. Motion updates only a preview.
Releasing the primary button commits one `scene.transform` or
`mesh.transform_components` transaction, including
when the pointer is outside the viewport. Undo/Redo therefore applies to the
whole gesture. Returning exactly to the starting value emits no command.

Escape, focus loss, or a tool/mode change cancels the gesture. Escape and focus
loss restore the numeric preview that existed before the drag. If the document
revision, project identity, or selected object changed, cancellation discards the
stale preview instead. Releasing after cancellation cannot commit it. A second
Escape with no active gesture retains the existing Reset behavior.

Nearly end-on or very short projected handles are hidden; use numeric values for
those channels. Navigation is held while a transform gesture is active so its
screen-to-axis calibration does not change halfway through the drag.

Object gizmos and numeric controls follow the timeline's session-local **Auto-key
transform edits** policy. When it is off, a committed gesture is one
`scene.transform` base-pose command. When it is on, the same gesture commits one
`animation.set_transform_keyframe` command at the current frame, using the
displayed evaluated pose as its starting value. A key at that frame is replaced
atomically and keeps its existing interpolation; a missing key defaults to
Linear. Numeric Apply uses the same path. The preview and Frame Selected use
the current-frame pose, and changing frames resynchronizes the draft. Agents
continue to use explicit animation commands; the native auto-key checkbox does
not alter headless or bridge semantics.

The timeline also includes a compact keyframe editor. Object and property filters
keep the strip readable; transform keys are gold and shape-weight keys are blue.
Click a marker to select its exact stored frame, or use the exact-key list when
keys overlap or sit outside the visible playback range. Apply edits timing,
interpolation, transform values, or shape weights in one transaction. Delete,
undo, redo, Save, and agent `ui_busy` guards use the same transaction boundary.

## Navigation and framing

| Preset | Orbit | Pan | Zoom |
|---|---|---|---|
| 3ds Max | Alt + middle drag | Middle drag | Wheel |
| Blender | Middle drag | Shift + middle drag | Wheel |
| Maya | Alt + primary drag | Alt + middle drag | Wheel |

Navigation changes only the viewport camera and creates no scene revision or
undo entry. Frame Selected uses visible evaluated geometry at the current
animation frame in Object mode, or the undeformed source cage in component
modes. Both modes use the current animated object transform and any explicit
transform preview. With no selection, it frames all visible objects. Hidden and
empty geometry cannot move the framing target. Framing itself does not mutate
scene content or history. **Frame All** explicitly frames every visible object,
even with an active selection; `Home` invokes it in all three presets. `5`
switches between perspective and orthographic projection in every preset. These
are shared EZEE bindings, with matching buttons and command-palette entries.
The viewport label identifies the current projection; the projection button
names the destination view. Changing projection preserves the camera target,
orbit, and distance, with matching apparent scale at the target plane.

The named-view controls now provide Top, Bottom, Front, Back, Left, Right,
Camera, and User. Axis views use an explicit orthographic camera with a stable
up vector; Camera follows the saved render camera, and User restores the orbit
view that was active before a named view. Viewport camera settings are
session-local and separate from the saved offline-render camera.

The **Camera clipping** section provides an automatic mode and explicit Near
and Far distances in meters. Automatic clipping scales with the orbit distance
and is bounded to a finite `1e-9`–`1e15` meter range; it keeps small parts and
large scenes inside the depth range while the near/far ratio stays useful for
depth precision. Manual clipping accepts only finite positive values with
`1.01 <= Far / Near <= 1,000,000`; invalid edits leave the previous pair in
place and show the reason beside the controls. `Frame selected` and `Frame all`
restore automatic clipping so framing remains a recovery action after a
manual range hides the scene. CPU picking uses the same bounded ray segment as
the projection, so surfaces outside the active range cannot be selected.

The viewport dolly accepts the same scale range (`1e-6`–`1e12` meters) and
ignores non-finite wheel input. Camera clipping and zoom are viewport state;
they never create scene revisions, undo entries, or changes to the saved render
camera.

## Command palette

Press `F3` to open the native action palette. The search field matches action
names and descriptions without regard to case. Every currently shipped native
action appears in the catalog, including modeling, selection, transform,
history, save, projection, and named-view actions. The active Max, Blender, or
Maya profile's shortcuts are shown beside each entry, with `[mesh]` marking a
mesh-context binding. Selecting an entry executes the same action path as its
toolbar or keyboard binding. The palette is a human-facing index of the native
editor actions. Scene-edit commands are available through the generated public
registry in `docs/COMMAND_REFERENCE.md`. Native-only view/tool actions remain
in this UI catalog; unifying both action domains remains open.

Right-clicking the viewport opens a context menu backed by the same native
action catalog. It lists the action label, active-profile shortcut, and
description, then dispatches through the same `EzeeApp::action` path as F3 and
keyboard input. This keeps mouse-first access consistent with search. The
generated scene-command registry is available through `command.registry` and
`ezee_commands`; native-only actions remain a separate UI catalog.

The bottom status bar reports the operation message plus the current selection
mode, active tool, current transform orientation, snapping state, meter units,
animation frame, and session-local Auto-key state. Component orientation follows
the Local/World setting; Object mode uses World. Snapping is fixed Off for now.

The toolbar's **Edit shortcuts** button opens the active profile's override
editor. It edits only the key portion of each shipped binding; modifiers and
mesh context stay visible and unchanged. Empty keys are valid unbindings.
Duplicate chords are blocked on Apply and identify both actions, with a
one-click unbind action for the second entry. Applying is atomic, Reset preset
removes the active profile's overrides, and the override file is separate from
`assets/keymaps/presets.json`.

## Modeling operation panel

Extrude, Inset, Loop cut, Bevel selection, and Bevel all-edges entries open a
non-modal **Operation** window. Distance, position, width, segments, and profile
changes preview through the exact validated command against a disposable scene.
**Preview in viewport** starts enabled. Preview geometry and IDs match the next
Apply, while revision, history, journal, source selection, and allocation
watermarks stay unchanged. Invalid values clear the candidate and show committed
geometry with the kernel error. Source picking, vertex markers, and gizmos pause
during preview; camera orbit, pan, zoom, and framing remain available.

Apply commits one undoable command and closes the panel. Escape, Cancel / Close,
or Undo/Redo while the panel is open cancels its candidate without modifying
history. Reset values changes only this operation's defaults; switching tabs
replaces the candidate. Changing mode/tool or issuing another native scene edit
discards the preview. Other numeric drafts suspend modeling previews until those
drafts are applied or reset.

An active preview participates in dirty-document tracking. Native Save includes
its command in the atomic save transaction, and a failed disk write leaves the
preview and history intact. Turning Preview off makes parameters-only editing
available and excludes those values from Save. Native Render PNG requires Apply
or cancellation. Live-agent reads, diagnostics, renders, and dry runs use the
committed scene; live-agent writes return `ui_busy` while a preview is pending.

Candidates cache by project UUID, revision, frame, and full command. Evaluating
large meshes still runs synchronously on parameter changes; turn Preview off
when necessary. Loop cuts support hover placement and pre-commit pointer sliding.
Existing-edge slide, falloff, and expensive operation progress remain planned.

## Verification boundary

`cargo test -p ezee-app --locked interaction::tests` sends press, motion,
release, modifier, keyboard, focus, and wheel events through egui's actual
`Response` handling. The cases cover component replacement/toggles, empty space,
all three presets' transform hotkeys, axis drags, one-command undo/redo,
Escape/focus loss, zero-net drags, stale revisions, release outside the widget,
camera-only orbit/pan/zoom, named views, preview-pose picking, markers, and the positive-scale
clamp. Camera tests additionally cover occlusion, frame-aware evaluated bounds,
Frame All with active selections, preview and hidden-object bounds, parallel
orthographic rays, projection round trips, all six axis views, render-camera
conversion, and object/component picking in both projections. Keymap tests
resolve `Home` and `5` in every preset.

A native GPU smoke capture checks the rendered viewport shell. These checks do
not claim complete modeling-fixture coverage, OS input delivery, display scaling,
window switching, or supported-platform parity; those remain in the roadmap.

Use `ezee-app --smoke artifacts/native-smoke-orthographic.png --smoke-orthographic`
to capture the modeling fixture after the production Frame All, projection, and
named-view actions. The fixture verifies these actions leave the scene summary
unchanged.
The inspected RTX 3090 Ti/Vulkan capture is `docs/images/orthographic.png`.

Use `ezee-app --smoke artifacts/native-smoke-auto-key.png --smoke-auto-key` to
exercise the native current-frame commit path. It verifies the base transform
is unchanged while a frame-10 key receives the edited pose. The inspected
capture is `docs/images/auto-key.png`.

Use `ezee-app --smoke artifacts/native-smoke-operation-panel.png
--smoke-operation-panel` to exercise the native operation path. It verifies
18 preview cases (six tool/mode combinations across three profiles) preserve
the committed document and journal, cancel without dirty content, reject
agent writes, frame the candidate, and produce exact Apply geometry in one
transaction. It verifies Undo/Redo, failed Save retention, and atomic Save/reopen
against a fresh preview after undo advances the allocation watermarks. Unit
tests cover invalid geometry/modifier feedback, cache replacement, disabled
previews, blocked drafts, and redo preservation.
The inspected RTX 3090 Ti/Vulkan capture is
[Operation panel](images/operation-panel.png).

The current preview capture is [Modeling preview](images/modeling-preview.png).
The Windows Computer Use helper could enumerate the test window but timed out
capturing it during this verification. OS mouse/keyboard delivery remains
unverified for this milestone; the native smoke calls production handlers.

Use `ezee-app --smoke artifacts/native-component-transforms.png
--smoke-component-transforms` to verify component preview, one-command Apply,
Undo, and Redo through the native path. The fixture leaves a small validated
preview visible with its gizmo and Apply/Reset controls. Inspected RTX 3090 Ti/
Vulkan capture: [Component transforms](images/component-transforms.png).

Use `ezee-app --smoke artifacts/native-diagnostics.png --smoke-diagnostics` to
open the read-only Mesh diagnostics window on an open-boundary fixture. It
reports four boundary warnings without changing revision or history. Inspected
RTX 3090 Ti/Vulkan capture: [Mesh diagnostics](images/mesh-diagnostics.png).
