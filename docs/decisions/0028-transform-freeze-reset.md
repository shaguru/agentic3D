# Decision 0028: non-destructive transform freeze and explicit reset

Date: 2026-10-28

Status: implemented and verified in the transform-freeze milestone.

## Decision

Add an editable XForm modifier and shared Freeze/Reset commands. Freezing a
transform must preserve the evaluated world-space object, including a
nonuniformly scaled Bevel, rotated Mirror, target-specific stack visibility,
and animated shape keys. Applying the object's transform directly to its
source cage would change the inputs of those modifiers, so Freeze instead
appends an enabled XForm after the existing stack and resets the object TRS.

Persist `TransformModifier` as `{"type":"transform", ...}` with object-local
modifier ID, name, TRS, enabled state, and separate viewport/render visibility.
Schema 19 adds this modifier type. Schemas 1–18 migrate in memory without
rewriting their original files. Unknown schema versions still reject.

## XForm evaluation

`modifier.add_transform {object_id, name, transform}` appends an ordinary
editable modifier. Its input is the previous stack result. Apply scale,
intrinsic XYZ rotation, then translation using the existing `Transform`
conventions. Transform authored corner normals using the inverse-transpose
linear matrix and normalize them. Retain component IDs, polygon loops, UVs,
materials, and allocation watermarks. Validate finite values and strictly
positive scale using the same limits as object transforms.

An XForm supports common modifier controls: set, reorder, remove, prefix apply,
mute, viewport/render visibility, inspection, save/reopen, and journal replay.
It participates in the existing evaluation cache dependency key. Moving it
before a Bevel or Mirror intentionally changes that modifier's input space.

## Freeze

`scene.freeze_transforms {object_id, bake_animation:false}` samples the object's
TRS at the current scene frame, appends it as the final XForm, and sets the
base object TRS to identity. Source geometry, source component IDs, selection,
named sets, material data, earlier modifiers, shape targets, and shape-weight
tracks remain editable. Both viewport and render retain their world-space
result. The object pivot becomes the world origin because all TRS channels are
reset. Component editing continues to display the pre-stack source cage.

Object transform keyframes require explicit `bake_animation=true`. This keeps
the current-frame pose in the XForm and clears those transform keys; it does
not clear or freeze shape-weight animation. A saved project copy or Undo can
restore the original transform track. An exact identity sampled transform
needs no extra modifier, including after a repeated Freeze.

`TransformsFrozen` reports `object_id`, optional `modifier_id`, and
`animation_baked`. A fresh modifier uses a monotonic object-local ID; undo
branches do not reuse an allocated modifier ID.

## Reset

`scene.reset_transforms {object_id, clear_animation:false}` sets base TRS to
identity without adding an XForm or changing the cage/stack. This deliberately
changes the object's world placement. Object transform keys require explicit
`clear_animation=true`; clearing them keeps the identity base pose. Shape
targets and shape-weight animation remain intact.

`TransformsReset` reports `object_id` and `animation_cleared`. No object or
component is removed. Reset is distinct from resetting a native panel's draft
values, which only discards pending edits.

## Safety and verification

Both commands use the shared revision-guarded transaction, dry-run, undo/redo,
and journal paths. Validate the candidate and both evaluation targets before
committing; failures preserve mesh, stack, keys, selection, revision, allocators,
and history. Native previews use the same commands as Apply and Save, with
Cancel/Reset/failed-Save and live-agent draft guards.

Verification covers nonuniform scale and rotation, object translation,
target-specific modifiers, explicit animation gates, sparse animated shapes,
normal transformation, UV/material/ID preservation, modifier settings and
visibility, identity repeats, allocator exhaustion, save/reopen, replay,
generated contracts, Python/CLI/MCP, all input profiles, and the extracted
Windows package. Native OS pointer/keyboard delivery remains a separate gate.
