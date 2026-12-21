# Modifier and material animation

Property tracks extend the existing transform and shape-weight animation with
typed modifier and shared-material targets. The native editor, Python SDK,
CLI command batches, JSON-RPC, MCP, and live editor use the same commands.

## Data contract

A modifier target identifies an object, its stable modifier ID, and a typed
property. Moving a modifier in the stack does not change its target identity.
A material target identifies the shared material by name and a typed property;
its animation affects every object and face slot using that material.

```json
{
  "command": "animation.set_property_keyframe",
  "args": {
    "target": {
      "type": "modifier",
      "object_id": 1,
      "modifier_id": 1,
      "property": "bevel_width"
    },
    "keyframe": {
      "frame": 0,
      "value": 0.05,
      "interpolation": "linear"
    }
  }
}
```

The command registry is authoritative for the supported property names and
value shapes. Values are numbers, booleans, or scene-linear RGB triples;
they do not contain expressions or arbitrary JSON paths. A key contains
`frame`, `value`, and optional `interpolation` (`linear` by default or `step`).
Frames use the existing finite range 0–1,000,000. Interpolation is attached to
the outgoing key; the first/last value holds outside the keyed interval.
Stored base parameters remain editable independently of their sampled values.

## Supported properties

| Target | Properties | Value and interpolation |
|---|---|---|
| Bevel | `bevel_width`, `bevel_profile` | Scalar, Linear or Step. Existing geometry/profile restrictions apply. |
| Bevel | `bevel_segments`, `bevel_clamp_overlap` | Whole-number segments or boolean clamp; Step only. |
| Mirror | `mirror_merge_distance` | Scalar, Linear or Step. |
| Array | `array_count` | Whole number, Step only. |
| Solidify | `solidify_thickness`, `solidify_offset` | Scalar, Linear or Step. |
| Subdivision | `subdivision_levels`, `subdivision_render_levels` | Whole numbers, Step only. |
| Weighted Normal | `weighted_normal_strength` | Scalar, Linear or Step. |
| XForm | `transform_translation_x/y/z`, `transform_rotation_x/y/z`, `transform_scale_x/y/z` | Separate scalar channels, Linear or Step. Rotation uses degrees; scale stays positive. |
| Simple Deform | `simple_deform_angle` | Bend/Twist angle in degrees, Linear or Step. |
| Simple Deform | `simple_deform_factor` | Taper transverse factor, Linear or Step. |
| Material | `base_color`, `emission_color` | Scene-linear RGB triples, Linear or Step. Base-color alpha stays authored. |
| Material | `metallic`, `roughness`, `emission_strength`, `ambient_occlusion` | Scalar, Linear or Step. Existing PBR ranges apply. |

Names ending in `x/y/z` denote separate properties, for example
`transform_rotation_x`. Integer/boolean properties require explicit `step`
when setting a key; they are never rounded from interpolated floats. Insert
uses Step for these properties. Texture references, masks, axes, custom Bevel
curves, modifier visibility, and Array offset vectors remain unkeyed.

## Shared commands

| Command | Arguments | Purpose |
|---|---|---|
| `animation.set_property_keyframe` | `target`, `keyframe` | Insert or replace an explicit value at a frame. |
| `animation.insert_property_keyframe` | `target`, `frame` | Key the sampled value without manually supplying it. |
| `animation.remove_property_keyframe` | `target`, `frame` | Remove one key. |
| `animation.clear_property_track` | `target` | Remove the property track and expose its base value. |

Each successful write returns `PropertyAnimationChanged` with the target and
remaining keyframe count. Commands participate in revision guards, dry-run,
undo/redo, transactions, and command journals. Invalid values or unsupported
targets return structured errors and preserve committed state.

```python
bevel.set_keyframe("bevel_width", 0, 0.025)
bevel.set_keyframe("bevel_width", 24, 0.3)
app.set_material_keyframe("Paint", "base_color", 0, [0.025, 0.25, 0.48])
app.set_material_keyframe("Paint", "base_color", 24, [0.7, 0.13, 0.025])
```

`ModifierHandle` exposes `set_keyframe`, `insert_keyframe`, `remove_keyframe`,
and `clear_track`; sync/async clients expose equivalent target-based helpers.
`app.material(name, frame=...)` reports authored and evaluated values plus
property tracks. Object inspection includes modifier property tracks.
Generated commands and MCP `ezee_execute` use the JSON payload above.

Native projects use schema 22 (property tracks were introduced in schema 20).
Projects predating schema 20 migrate in memory with empty
property tracks; opening a file does not rewrite it. Saving writes the current
schema. Inspect compatibility before replaying an older command journal: the
journal contract requires an exact application/schema/registry match.

## Evaluation and interchange

Property sampling uses the requested scene frame for both viewport and render
evaluation. Shape keys still precede the modifier stack, and object transforms
still follow it. Shared material factors are sampled at that same frame.
Rendering an explicit frame must not change the saved current frame or bases.

Changing a base parameter does not overwrite its keys. Clearing the track
restores that base. Reordering modifiers keeps tracks attached to stable IDs;
removing a modifier removes its tracks. Material rename updates its targets;
material deletion removes its tracks under the existing user/unassign rules.
Detach copies compatible modifier tracks, and evaluated Attach clears the
baked object's modifier tracks while preserving shared-material animation.
Freeze/Reset object transforms retain property tracks.

Applying a prefix containing animated modifiers rejects until those tracks are
cleared. To bake a particular frame, explicitly copy its sampled parameters
into the bases, clear the corresponding tracks, then Apply. Undo can restore
the original tracks. Value validation does not prove every intermediate stack
produces valid geometry: evaluation at an incompatible frame returns the
existing modifier diagnostic. Test the intended range.

## Human controls

In Properties open **Property Animation**, choose a modifier/material target,
edit its value and Linear/Step mode, then key the current frame. Scrub the
timeline to inspect the result. The compact keyframe editor includes property
tracks for editing, retiming, interpolation changes, and deletion. Clear a
track to return to the authored base value. Drafts participate in the existing
Save/Reset/undo and live-agent write guards. The existing Auto-key checkbox
continues to govern object transform edits; property keys are explicit.

Native `.ezee` projects preserve editable tracks. Standard glTF export cannot
represent these modifier and material property tracks through the supported
animation subset; consult its warnings and use native projects for editable
handoffs. See [Interchange](INTERCHANGE.md).

![Property animation endpoint renders](images/property-animation-render.png)

![Native Property Animation panel and timeline](images/property-animation-native.png)

The reproducible example is `examples/property_keying_model.py`. Generated
command payloads and schemas are in [COMMAND_REFERENCE.md](COMMAND_REFERENCE.md)
and [REGISTRY_REFERENCE.md](REGISTRY_REFERENCE.md).
