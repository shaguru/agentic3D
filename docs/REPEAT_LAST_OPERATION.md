# Repeat last operation

Press **Shift+R** to apply the last successful repeatable modeling operation
to the **current selection**, using its previous parameter values. The
shortcut is shared by the 3ds Max, Blender, Maya, and EZEE profiles. It is a
normal editable keymap binding and survives keymap export/import.

Open **F3** command search and find **Repeat last operation**, or use the
viewport action menu. F3 keeps its existing search behavior.

For example, Extrude a selected face by 0.23 m and press Apply. The resulting
cap becomes selected. Shift+R extrudes that cap another 0.23 m. Select a face
on a different object and Shift+R applies the same distance to that current
face. Repeat keeps the previous values even if you have changed unrelated
operation-panel fields since the successful operation.

Each successful repeat executes one shared command transaction and creates
one Undo step. Undo and Redo restore the command's geometry and selection
lineage. Repeating itself does not open a numeric preview panel.

## Capture and lifetime

The recipe updates only after a repeatable native modeling operation commits
successfully through **Apply**, **Save** of an active modeling preview, or
Repeat. Opening a tool, changing its values, previewing, canceling, a failed
Apply, or a failed Save does not replace the recipe. A successful ordinary
Save without a modeling operation does not replace it either.

The recipe is session state guarded by the project UUID. New/opened projects
invalidate it. It is not stored in `.ezee` files, the document digest, or the
Undo stack. Undo/Redo in the same document does not consume or replace it.
An unsupported operation leaves the previous repeatable recipe available in
that project.

## Supported operations

| Operation | Captured values | Required current context |
| --- | --- | --- |
| Extrude | Distance, individual/region choice, explicit direction toggle/vector | Face mode with selected faces |
| Inset | Amount, percentage toggle, individual/region choice | Face mode with selected faces |
| Loop cut | Position, count, slide, absolute-offset toggle/value | Edge mode with exactly one current seed edge |
| Edge slide | Factor | Edge mode with selected edges |
| Bevel selection | Width, segments, profile/curve, miter, clamp, boundary mode | Current selected vertices/edges in the compatible mode |
| Bevel all | Width, segments, profile/curve, miter, clamp | Object or Edge mode on the current active object |
| Fill holes | Triangulation toggle and optional material slot index | Edge mode with complete selected boundary loops |
| Triangulate | No numeric values | Face mode with selected faces |
| Quadrangulate | No numeric values | Face mode with compatible selected triangles |
| Dissolve | No numeric values | Edge or Vertex mode with a supported selected region |
| Bridge loops | Spans, twist, taper | Edge mode with two compatible selected boundary loops |
| Connect edges | Segments and slide | Edge mode with a supported selected edge region |
| Connect boundary edges | No numeric values | Edge mode with exactly two supported current boundary edges |
| Weld | Distance | Vertex mode with at least two selected vertices |

All existing topology, material, shape-key, modifier, mask, boundary, and
geometry validation still applies. A recorded operation does not authorize
using an incompatible current selection. After an operation switches to Face
mode, repeating an Edge/Vertex-only tool requires selecting a compatible
current region and mode again. Bevel all retains its existing mode contract.

Knife, Detach, Attach, Boolean operations, Freeze transforms, and Reset
transforms are excluded from this milestone. Their point lists, object
ownership, explicit operands, naming, or animation-bake/clear choices need
their own repeat contracts. They do not replace an earlier supported recipe.

## State and failure handling

Pending drafts, active modeling previews, document dialogs, active pointer
gestures, and the native repeat action's dialog/selection gates block Repeat.
The blocked action preserves the draft, recipe, source scene, journal, and
history. Resolve or cancel the current interaction, then repeat.

The controller stores a sanitized parameter recipe. It does not store a
source object ID, component mask, Knife point, placement seed, attach list, or
Boolean operand. Preparation builds a new typed command using the current
selection and captures that scene's project UUID/revision. A later stale
commit is rejected by the shared transaction guard. A geometry failure
publishes no partial result and preserves the previous repeat recipe and
existing Redo history.

The native action is `ui.repeat_last`. Successful commands retain their
ordinary command names and carry journal origin
`{"client":"native","action":"ui.repeat_last"}`. Agent callers can inspect
and replay those explicit geometry commands; this feature adds no document
schema or persistent agent command.

## Implementation and verification

`RepeatOperation::record(scene, operation, parameters)` is a success hook.
Callers invoke it only after Apply/Save has published its transaction.
`prepare(scene, mode, blocked)` creates a disposable `PreparedRepeat` without
mutating the document; `commit(scene)` uses the captured project/revision and
one atomic shared transaction. The returned mode follows ordinary Apply.

Controller tests exercise current-cap Extrude/Inset chains, switching active
objects, sanitized parameters for every supported command, unsupported
capture, blocked/invalid/failed preparation and commit, stale identity,
source/candidate/journal preservation, one-step history, failed/successful
atomic Save capture, and journal replay. Keymap tests exercise Shift+R in both
Object and component contexts for every profile and keymap round trips.

`smoke_repeat_last_native` exercises production Apply and Save hooks, actual
Shift+R resolution and action dispatch, current-cap repeat, Undo/Redo,
draft/dialog blockers, failed Apply/Save retention, and project invalidation
across all four profiles. The standalone `smoke_repeat_last` fixture tests
the same recipe controller without the GPU-backed app shell. Native smoke
acceptance uses synthetic egui keyboard events; it does not claim physical
OS keyboard injection or completed manual usability testing.
