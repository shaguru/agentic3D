# Freeze, reset, and XForm

Freeze clears an object's position, rotation, and scale fields while keeping
its evaluated appearance through an editable final XForm modifier. Reset
clears those same fields and lets the object move to its identity pose.

![Freeze preview and explicit animation bake](images/transform-freeze.png)

## Freeze an object

In Object mode, select an object and choose **Freeze transforms** from F3,
Properties, or the viewport context menu. Preview the operation, then Apply.
The object transform becomes position `[0,0,0]`, rotation `[0,0,0]`, and scale
`[1,1,1]`. A new final XForm holds its previous transform. Undo restores the
object transform and previous stack in one step.

The source cage, UVs, material assignments, existing modifier settings, shape
targets, and shape-weight animation stay intact. Adding the XForm after the
stack keeps both viewport and render results in place, even with nonuniform
scale, Mirror, Bevel, or different viewport/render settings. Repeating Freeze
without an intervening object transform does not add another identity XForm.

With all TRS channels selected, the object pivot returns to the world origin.
Component modes still edit the original source cage before the modifier stack;
use Object mode to view its evaluated result. Custom object-pivot editing,
negative scale, and a general authored shear transform remain open.

## Select position, rotation, or scale

The Freeze and Reset operations can select any nonempty combination of
**Position**, **Rotation**, and **Scale**. All three start enabled. Freeze
sets only selected groups to identity and preserves world-space geometry and
shading in both viewport and render. The other numeric groups retain their
previous values. Reset sets the same selected groups to identity while leaving
the source and modifier stack alone, so world placement may change.

For example, freezing Rotation on an object with position `[3,-2,1.5]`,
rotation `[17,31,-23]`, and scale `[1.8,0.7,1.2]` leaves position and scale
unchanged and sets rotation to `[0,0,0]`. Its visible geometry stays in place.
Repeating the same freeze adds no compensation when those selected groups
already have identity values. An empty channel selection is rejected.

For stacks without a live Boolean, selective Freeze appends at most two
ordinary XForms after the existing stack.
With object matrices `M_old = T R S` and `M_new` after clearing selected groups,
their combined compensation is `C = inverse(M_new) M_old`. Clearing rotation
while retaining nonuniform scale generally produces shear: `inverse(S) R S`.
One TRS cannot express that matrix. Two existing XForms retain it without
discarding shear or changing the object fields that were kept. They remain
editable in the inspector; muting, moving, or deleting either can change the
result. With all groups selected, Freeze and Reset use the original full-TRS
implementation and preserve its modifier names and ID allocation.

These operations retain the existing kernel's positive finite TRS bounds.
Every compensating XForm scale must be greater than `1e-6`; its matrix, inverse
normal matrix, and intermediate evaluated mesh must remain valid. A shared
scalar can balance the two factors when an unbalanced reciprocal scale would
exceed those limits. Extremely anisotropic or ill-conditioned poses can still
be unrepresentable within two existing XForms. Such freezes fail atomically
with an error instead of approximating the pose. Source geometry, selection,
IDs, undo history, and the command journal remain unchanged on failure.

## Freeze a live Boolean stack

Changing an object's transform also changes the relative coordinates of each
live Boolean operand. Freeze therefore adds editable coordinate XForms before
and after every Boolean, followed by the usual final compensation. The Boolean
continues to evaluate both inputs in the same space; its following XForms return
the result to the original coordinates for subsequent XForms and Booleans. UVs and
material assignments follow the preserved surface. Source cages, existing
modifier settings, Boolean operations, and cutter objects are retained.

These supporting modifiers are named **Frozen Boolean <id> coordinates** and
**Restore Boolean <id> coordinates**. Muted Booleans receive them too, so enabling
the Boolean later uses the intended coordinates. They are ordinary XForms:
editing, muting, reordering, or deleting one changes its compensation and can
change the visible result. Multiple factors represent nonuniform scale and
rotation without discarding shear. Live Boolean stacks can therefore receive
more than two new XForms.

The same Boolean surface can receive a different valid triangle diagonal after
an affine coordinate change. Freeze therefore permits only **Boolean** and
**XForm** entries after the first Boolean. Other suffixes, including Subdivision,
Simple Deform, Bevel, Weighted Normal, Mirror, Array, and Solidify, reject the
operation before any changes. This also applies to disabled entries and either
viewport/render visibility state, so enabling them later cannot expose a changed
topology-dependent result. Apply the stack through the affected modifier first,
or move it before the first Boolean when that matches the intended workflow.
Modifiers before the first Boolean remain supported. An identity Freeze still
adds nothing and does not require changing the stack.

The same guard follows every authored Boolean consumer transitively. Freezing an
ordinary cutter can change its coordinate representation and the triangulation
of an object that uses it as an operand. Freeze therefore inspects the root and
all downstream consumers, including muted or hidden references, in deterministic
object order before allocating compensation modifiers. If any affected consumer
has an unsupported suffix, the entire command rejects with that object's and
modifier's IDs; no part of the scene or history changes. This applies to both
full and selective Freeze whenever compensation is needed. Identity requests
remain harmless no-ops even when that graph contains an unsupported suffix.

The cutter remains editable and its animation continues to update the frozen
target. Freeze does not bake the Boolean output or the cutter. The existing
explicit animation permission still applies to transform keys on the object
being frozen; it does not remove transform keys from its operands.

Both forward and inverse coordinate factors must satisfy existing finite XForm
bounds. Each inverse scale must exceed `1e-6`, and world and normal matrices must
remain stable. Unsupported Boolean geometry or unrepresentable compensation
rejects the whole command atomically, retaining source data, selection, modifier
IDs, history, and the journal. Repeating Freeze when the requested channels
already have identity values adds no supporting modifiers.

Full Freeze returns the final compensation XForm ID. A proper subset of channels
returns all newly allocated supporting XForm IDs in stack order. Selecting all
three channels delegates to full Freeze and retains its final-ID result.

## Animated object transforms

Objects with transform keys reject Freeze until **Bake transform animation at
current frame** is enabled. Set the desired timeline frame first. This places
the sampled transform in the XForm and removes the object's transform keys.
It is a current-frame snapshot of object motion; shape-key weight animation
continues through the retained stack. Save a separate project when you need
both editing setups. Undo restores the transform animation in the same session.

The same explicit gate applies when only some transform groups are selected.
Transform keys store combined TRS poses, so an authorized selective Freeze
samples the entire pose at the current frame, clears selected groups, retains
the unselected sampled groups, and removes the object's whole transform track.
Selective Reset does the same sampling and track removal after explicit
**Clear transform animation** permission, without adding compensation.
Shape-weight keys, modifier-property tracks, and material-property tracks are
preserved. This is a single-frame bake, not a conversion of object motion into
animated XForm channels.

## Reset an object

Choose **Reset transforms** in Object mode. This sets object TRS to identity
without an XForm, so its world placement can change. The source cage and
modifier stack are retained. Transform-keyed objects require the separate
**Clear transform animation** option. Shape keys and their animation survive.
Preview the new placement before Apply. Cancel restores the committed scene.

**Reset values** inside either operation panel only resets the pending panel
options; it is not the scene Reset transforms command.

## Edit an XForm modifier

Add an XForm in the modifier inspector or inspect the one created by Freeze.
Its numeric position, XYZ rotation in degrees, and positive scale transform the
previous stack result. Move it before another modifier when that modifier
should operate in the transformed space. Enabled, Viewport, and Render flags
work like the other modifiers. Removing or muting a frozen XForm removes its
compensation and changes the visible object; Undo restores it.

XForm preserves topology, component IDs, UVs, and material assignments. Authored
corner normals use the inverse-transpose matrix, so nonuniform scale preserves
their shading directions. Apply uses the usual explicit-target stack-prefix
rules, including existing shape-key guards.

## Python and agents

```python
with Client(binary="ezee.exe") as app:
    obj = app.create_cube("Frozen prop")
    obj.transform({"translation": [2, 0, 1],
                   "rotation_degrees": [0, 0, 30],
                   "scale": [1.5, 0.75, 1]})
    frozen = obj.freeze_transforms()
    assert frozen["modifier_id"] is not None
    obj.reset_transforms()
```

Shared command names are `scene.freeze_transforms`, `scene.reset_transforms`,
and `modifier.add_transform`. `bake_animation` and `clear_animation` default to
false. `TransformsFrozen` returns the object ID, optional new modifier ID, and
`animation_baked`. `TransformsReset` returns the object ID and
`animation_cleared`. These flags report whether existing keys were removed.
The SDK exposes sync/async helpers and generated typed methods; CLI batches,
MCP, dry runs, journals, and the live editor use the same Rust commands.

Selective operations use separate command names, leaving the legacy command
payloads and results unchanged:

```json
{
  "command": "scene.freeze_transform_channels",
  "args": {
    "object_id": 1,
    "channels": {"translation": false, "rotation": true, "scale": false},
    "bake_animation": false
  }
}
```

Use `scene.reset_transform_channels` with the same `channels` object and
`clear_animation` in place of `bake_animation`. `TransformChannels` defaults
each omitted group to `true`; write all three booleans for an explicit mask.
All-false masks and unknown fields are rejected. `TransformChannelsFrozen`
reports `object_id`, the applied `channels`, ordered `modifier_ids`, and
`animation_baked`. Without Booleans, there are zero, one, or two new IDs; a live
Boolean stack can require additional coordinate XForms as described above.
`TransformChannelsReset` reports `object_id`,
`channels`, and `animation_cleared`. Both animation flags default to false on
input and report whether existing transform keys were removed on output.
Dry-run previews, undo/redo, save/open, and journal replay share these commands
and deterministic modifier allocations.

The sync/async SDK and object handles expose `freeze_transform_channels` and
`reset_transform_channels` with explicit `translation`, `rotation` and `scale`
booleans. For rotation only, pass `translation=False, rotation=True, scale=False`.
`examples/transform_channels_model.py` produces the selective comparison;
`START_TRANSFORM_CHANNELS_DEMO.cmd` opens its packaged result.

Schema 19 persists XForm. Older readable projects migrate in memory and remain
unchanged on disk until saved. Run `examples/transform_freeze_model.py` for a
saved/reopened/replayed comparison and CPU render; the portable build includes
`START_TRANSFORM_FREEZE_DEMO.cmd`.

![Frozen animated shape, reset object, and editable XForm](images/transform-freeze-render.png)
