# Animation keyframe editing

The compact native keyframe editor operates on transform keys, shape-key
weights, and supported modifier/material property keys. All writes use the
existing shared Set/Remove-key commands, so native editing, Python, CLI, and
MCP share validation, undo, native save/reopen, and command-log replay.

## Animation Library

Expand **Animation Library** above the dope sheet to work with persisted,
reusable actions and clips. After keying an object's transform or shape-key
weights, enter an action name and choose **Add action** to capture those
authored tracks. Select an existing action to duplicate it under a new name. With an object
active, choose an action and press **Assign to active** to replace that
object's transform and shape-key weight tracks; matching shape keys use stable
IDs first and names as the portable fallback. Create a clip by choosing an
action, entering clip and action frame ranges, and optionally enabling
**Loop**. These controls issue the same `animation.add_action`,
`animation.duplicate_action`, `animation.assign_action`, and
`animation.add_clip` commands exposed to Python, CLI, and MCP. Editing the contents of an existing
action remains an agent/API workflow until the richer action editor is added.

## Select and edit an exact key

Expand the timeline to show **KEYFRAME EDITOR**. Choose an object and property
filter, then click a key marker or use **Select exact key…**. The exact-key
list preserves subframe values. Clicking empty track space scrubs to an integer
frame; selecting a key outside the playback range does not silently change
that range.

**Frame** retimes the selected key. Transform, shape-weight, interpolation,
and supported property controls edit its staged values. **Apply key** or Save
commits one undo step; **Reset key** discards the edit. Retiming rejects an
occupied destination. **Delete key** removes the selected committed key and
requires any pending edit to be applied or reset first.

Shape controls retain the target's blend policy: legacy override weights use
`[0,1]`, while imported additive targets accept finite signed values and values
above one. Selecting a target starts its weight editor at the sampled current
weight; an unkeyed target uses its saved default. The shape inspector displays
the blend policy, default and evaluated weight. See [morph import](GLTF_MORPH_IMPORT.md).

## Select and retime multiple keys

1. Select a committed key, then **Shift-click** more exact markers to add them.
   **Ctrl-click** toggles membership. The **Key selection mode** chooser also
   provides Replace, Add, and Toggle for keyboard users. These modes apply to
   both markers and **Select exact key…**; the exact-key list preserves
   subframes. Add and Toggle change the selection without scrubbing the scene.
2. The selected-key count includes tracks hidden by the current object/property
   filters. Filter changes retain the selection, allowing keys from different
   objects and property tracks to be selected together. Choose All objects and
   All properties to inspect all markers, or **Clear key selection** to start
   again. Plain Replace selection returns to the existing single-key editor.
3. Choose **Retime selected keys...** to create a distinct retime draft. Choose
   **Offset** and enter a signed **Frame offset**, such as `10` or `-2.25`, or
   choose **Scale around pivot** and enter **Pivot frame** and **Time scale**.
   Every selected key uses those explicit settings; values and interpolation
   remain exactly as authored. Integer and boolean property keys retain Step
   interpolation. Selection and filters are locked while a key edit, duplicate,
   or retime draft is unfinished.
4. Choose **Preview retime**. The viewport uses a disposable candidate sampled
   at the first selected key's destination. Every shifted key is present in
   that candidate. If needed, only its temporary playback range expands to
   include the destinations. Labeled **Retime draft** rings identify proposed
   destinations within the displayed playback range. The committed current
   frame, playback range, history, and command journal stay unchanged.
5. Choose **Apply retime** or Save to move the entire selection as one undo
   step. Apply keeps the destination keys selected. **Cancel retime** or Escape
   discards the draft and candidate. Failed Save retains the editable draft,
   committed scene, and existing undo/redo history.

Every destination must be finite and in `[0, 1000000]`. A zero offset or a
moving key that collapses within the `0.00001` frame tolerance of its original
frame is rejected. Retime arithmetic uses `f64`; authored destination frames
use `f32`, so movement that disappears during that conversion, or selected
destinations that collapse within tolerance on one track, is rejected too.
Invalid input remains visible instead of being silently clamped. Changing the
mode, offset, pivot, or scale invalidates the current viewport candidate until
Preview is requested again.

**Scale around pivot** uses `destination = pivot + (source - pivot) * scale`.
The pivot starts at the committed current frame and remains an explicit,
editable `f64` value. It must be finite; it can lie outside the playback range.
Time scale must be finite and nonzero. A scale of `2` spreads times twice as
far from the pivot; `0.5` brings them halfway toward it. A negative scale
reverses their order: with pivot 10 and scale -1, keys at 0, 10, and 20 move to
20, 10, and 0. Exact subframes are retained subject to destination `f32`
precision. Values and interpolation move with each key; the tool does not
resample animated values or change Linear/Step semantics.

Keys exactly on the pivot remain stationary and are allowed when another key
changes. Untouched pivot keys generate no Remove or Set command. A retime that
leaves the whole selected set unchanged rejects without history, including
scale `1`, a pivot-only selection, or a symmetric reversal of identical keys.
Reversal can place a key onto another selected key's vacated frame using the
same atomic transaction as offset retiming. The committed current frame and
playback range remain unchanged for both modes.

Selection and source validation identify the exact authored frame. Native
transform and shape tracks can contain distinct frames closer than `0.00001`.
Because the shared Remove-key commands affect every key within that tolerance,
retiming rejects a moving source whose actual removal footprint contains an
unselected neighbor. Cancel the draft and include the neighbor to proceed;
the selected destinations must still remain distinct after rounding. When one
Remove consumes several selected sources, the batch emits that removal once
and restores every consumed selected snapshot at its validated destination,
including a stationary pivot key if it was consumed. A pivot key left untouched
can safely remain beside an unselected close neighbor. Single-key
editing and deletion reject nearby neighbors for the same reason. Duplication
can still copy either exact close source to an empty destination safely.
Modifier/material tracks already reject such close source spacing on load.

A destination cannot overlap an **unselected** key on the same track. Keys on
other tracks may use the same frame. Moving onto another **selected** key's
vacated source frame is allowed: the atomic transaction removes every source
before inserting any destination. No existing key is implicitly overwritten.
For example, selecting keys at 0 and 10 and applying offset 10 produces keys
at 10 and 20 while preserving both original values. Selecting only frame 0
with that offset rejects because the unselected frame-10 key is occupied.

## Box selection and pointer retiming

Drag from **empty track space** to draw a selection box across the visible
transform, shape-weight, modifier, and material rows. A key is included when
its marker center lies inside the rectangle and inside the visible track
viewport. The selection updates while you drag; release keeps the selection.
The original authored frame and full key snapshot remain its identity,
including subframes and distinct close keys.

**Replace** replaces only the keys visible at the start of the box gesture.
It preserves selections hidden by object/property filters, vertical scrolling,
or the displayed playback range. **Shift** adds and **Ctrl** toggles each
enclosed key once against the selection at the start of the gesture. The
**Key selection mode** chooser provides the same modes. A box does not change
the current frame, playback range, animation values, or undo history. Use
**Clear key selection** when you want to remove hidden selections too.

Drag a **selected marker** horizontally to retime the whole selection, including
selected keys on hidden tracks. Dragging an unselected marker first applies
the current selection mode. A plain click still replaces the selection with
that exact key and scrubs to its frame; dragging an already selected marker
retains the selection. Add/Toggle clicks do not scrub. Empty-space clicks still
scrub to an integer frame.

The pointer's horizontal displacement becomes an offset in frames, preserving
the original subframe spacing. Proposed marker rings and a disposable viewport
candidate update while dragging. Invalid destinations show an error and discard
the candidate. Destination collisions, close-source removal footprints, bounds,
and `f32` collapse use the same guards as numeric retiming.

**Release stages the draft; it does not commit it.** Adjust the named
**Frame offset** control if needed, choose **Preview retime** after typing a
change, then **Apply retime** or Save to publish one atomic undo step. The
committed current frame, playback range, values, and interpolation stay intact.
Saving or applying while the pointer is still held is blocked.

Escape, application focus loss, leaving the track viewport while held,
scrolling, or a changed viewport cancels an active gesture. A changed scene
revision, current frame, playback settings, or project cancels both active
gestures and released pointer drafts. Cancel restores the pre-gesture selection
whose source snapshots remain valid. **Cancel retime** does the same for a
released drag draft. Alt, middle-button, and right-button navigation do not
start box selection or retiming. Wheel scrolling and scrollbars remain available
between gestures; there is no edge auto-scroll or movement beyond the viewport.

The exact-key chooser with Add/Toggle/Replace and the numeric retime controls
provide the full keyboard alternative. Timeline rows publish names and take
keyboard focus when pressed, keeping global modeling shortcuts out of the
interaction. Focused numeric/text controls and open choosers retain their input.

This is a bounded box-selection, drag, offset, and pivot-scaling workflow.
The core now persists reusable named `AnimationAction` records containing
transform and shape-key tracks, plus named `AnimationClip` strips that map a
timeline range to an action range. `Scene::evaluate_object_in_action_at` and
`Scene::evaluate_object_in_clip_at` provide deterministic, read-only sampling;
clips can clamp or loop and actions can be duplicated under a new name. The
Typed CLI/Python/MCP authoring commands now cover adding, duplicating,
assigning, and instancing these actions and clips. Native editor authoring,
property tracks
inside actions, and a full dope-sheet/curve editor remain open roadmap work.

## Duplicate a committed key

1. Select one exact key. Apply or reset any pending edit before continuing.
2. Choose **Duplicate key...**. This starts a distinct duplicate draft with a
   proposed destination one frame after the source. The source key remains in
   place. The destination may be changed before any write occurs.
3. Enter **Destination frame**, including a subframe if needed. The frame must
   be finite, in `[0, 1000000]`, and empty on that same track. The source frame
   is occupied and rejects too. Keys within the editor's `0.00001` frame
   tolerance count as occupying the destination. Other tracks can contain keys
   at the same frame.
4. Choose **Preview duplicate** to view a temporary scene at the destination
   frame. The source scene, current frame, history, and journal are unchanged.
   For an out-of-range key, only the temporary candidate's playback range grows
   to include that frame; Apply/Save retains the authored playback range.
   A labeled **Copy draft** marker identifies the proposed key in the timeline
   when it lies inside the playback range. Changing the destination invalidates
   the viewport candidate until Preview is requested again.
5. Choose **Apply duplicate** or Save to insert one key as one undo step. Apply
   selects the new committed key for further editing. **Cancel duplicate** or
   Escape discards the temporary draft and candidate.

Duplication copies the committed source key's exact values and interpolation.
Only the destination frame is editable in a duplicate draft. It does not copy
unapplied source-value edits or sample a new value from the animated scene.
Integer and boolean modifier keys retain Step interpolation; RGB, scalar,
transform, and shape-weight keys retain their authored interpolation.

Occupied or invalid destinations preserve both source and destination keys.
Invalid input stays visible and blocks Apply/Save; it is not clamped to another
frame. Fix the input and Preview again, or Cancel. A failed disk write retains
the live document, undo/redo history, and editable duplicate draft.

## Source and publication guards

Each selected source remembers the project, track, exact source frame, and
complete committed key snapshot. Multi-key drafts retain every source snapshot.
Changing/removing that source or replacing the project makes it stale. A new
key at the destination blocks publication. A viewport preview also requires
the exact scene revision and draft; scene changes, destination edits,
cancellation, or a failed preview prevent old pixels from being reused.

Other unfinished drafts, document dialogs, and active transform drags block
key publication. An unfinished duplicate participates in document-dirty state,
save prompts, history guards, and the live agent's `ui_busy` protection. A
multi-key retime participates in the same guards, including invalid offsets.
Agents continue to read committed geometry and animation.

The duplicate action emits exactly one of
`animation.set_transform_keyframe`, `animation.set_shape_key_keyframe`, or
`animation.set_property_keyframe`. It never emits a Remove-key command. The
native command origin labels the operation `animation.duplicate_key`; that is
a history label, not a new API command. Agents can inspect a source key and use
the existing typed Set-key commands with the appropriate revision guard and
explicit destination check. Those general Set commands retain their documented
insert-or-replace behavior.

Multi-key retiming uses the existing Remove-key and Set-key commands in one
batch. The native history origin is `animation.retime_keys`; it adds no API
command, file field, or alternate animation storage. Playback-setting and
SetFrame commands used for its preview are never included in Apply or Save.
Source checks and all destination collision checks run before publication.

## Keyboard and verification

The selection-mode and exact-key choosers, Offset/Scale mode buttons,
destination/offset/pivot/scale spin buttons, and Preview/Apply/Cancel
buttons publish named AccessKit controls and participate in Tab traversal.
Arrow keys adjust the focused numeric destination; Enter activates the focused
button. A visible focus outline distinguishes keyboard focus from hover.
Focused animation controls own their keyboard input so global modeling
shortcuts do not act on those keystrokes. Escape closes an open chooser before
it cancels a draft; Escape within the editor also discards a draft.

Module regressions cover transform, shape-weight, scalar/RGB/integer/boolean
property keys; source-value and interpolation preservation; preview and Cancel;
collision/invalid/stale rejection; failed and successful Save; one-step undo and
redo; reopen; journal replay; live-agent guards; and keyboard/named controls.
The existing native keyframe and property-keying smoke workflows also exercise
duplication. Multi-key regressions additionally cover exact Add/Toggle/Replace,
hidden-track selection, simultaneous source/destination overlap, cross-track
destinations, `f32` collapse, and all-source snapshot checks. Time-scaling
regressions include expansion/compression/reversal of every supported typed
track, stationary pivot keys, whole-selection no-ops, exact close-source
removal footprints, mode/pivot/scale preview invalidation, and named keyboard
controls. The dedicated
`--smoke-multi-key-retime` native workflow exercises preview/Cancel, same-track
collisions, overlapping selected frames, one-step history, live-agent guards,
and failed/successful Save and reopen.
The `--smoke-multi-key-scale` workflow exercises a stationary pivot, negative
scale reversal onto selected source frames, invalid input, preview/Cancel,
one-step history, Save failure/success, and reopening the result.
These scripted checks do not establish native OS input or
screen-reader acceptance.

The `--smoke-timeline-drag` workflow drives the actual timeline widgets with
synthetic pointer press/move/release events: box selection across three typed
rows, live drag preview, release without publication, Cancel, explicit Apply,
one-step undo/redo, and Save/reopen. Focused pointer regressions also exercise
hidden-selection policy, Add/Toggle, exact marker clicks, numeric refinement,
Escape/focus/viewport/scroll cancellation, stale revision/frame/project guards,
and collision rejection. They make no native OS pointer acceptance claim.
