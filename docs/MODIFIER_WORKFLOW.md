# Add Modifier catalog

In Object mode, select an object and open **Properties → Modifiers → Add
Modifier…**. The menu groups the available types using the same taxonomy as
the command registry:

| Category | Modifiers | Familiar search terms |
|---|---|---|
| Geometry | Bevel, Mirror, Array, Solidify, Subdivision | Chamfer, Symmetry, Clone, Shell, TurboSmooth |
| Deformation | Simple Deform | Bend, Twist, Taper |
| Transform | XForm | Transform |
| Normals / Surface | Weighted Normal | Smoothing |
| Boolean | Boolean | CSG, Union, Difference, Intersection |

Use **Search modifiers** to filter names and familiar aliases. The menu
choices retain their established command names and modifier settings. For
example, **XForm** adds a `transform` modifier through
`modifier.add_transform`; **Shell** finds Solidify. Each modifier appears once
even when the registry exposes more than one creation command for it.

Adding a Bevel uses the current modeling Width, Segments, Profile, Miter,
Clamp Overlap and custom profile settings. A nondefault Miter, Clamp Overlap
or custom profile uses the Bevel Options command. The catalog creates an
all-edge closed-source Bevel; **Add Bevel from selection** remains the
separate action for explicit component masks and boundary choices.

Most choices append an editable modifier immediately and create one undo
step. Simple Deform starts at zero angle so it can be configured without
moving the mesh unexpectedly. Boolean opens an operand panel first. Choose
a distinct operand object and the desired operation, then validate or add
the modifier. Opening or cancelling that panel does not author a modifier.
See [Boolean modeling](MODELING_BOOLEAN.md) and
[Simple Deform](SIMPLE_DEFORM.md) for their settings and geometry limits.

Finish a pending transform, component edit or modifier-settings draft before
adding another modifier. This also protects staged edits while using an
agent in the same document. The catalog uses the editor's existing command
dispatcher and shared history rather than modifying scene data directly.

## Verification workflow

Run the native `--smoke-modifier-catalog` workflow with a capture path. It
verifies every catalog type against the runtime inventory for each shipped
input profile and exercises the real editor Add Modifier dispatcher.

The workflow checks typed defaults, exactly one creation history step,
native Save/reopen, native Undo/Redo, source-independent command replay,
and evaluated geometry. Bevel verifies the configured Bevel Options route.
Boolean verifies that opening its panel preserves scene/history, then adds a
Difference between two translated overlapping cubes. The result must be
closed and its independently computed volume must match the analytic cube
overlap. A pending transform draft must block Add Modifier and remain intact.

The capture's `.modifier-catalog.json` companion records `profiles`,
`choices`, `case_count`, `modifier_case_count`, `immediate_case_count`,
`boolean_case_count` and per-case `records`. The records identify the profile,
phase, modifier, actual command and verified behavior. With four profiles,
there are 32 immediate additions, four Boolean workflows and four separate
pending-draft guard records. The smoke ends with a fresh selected cube ready
for the catalog to be opened normally.

This synthetic controller workflow supplements the menu's keyboard and
accessibility-tree tests. Actual Windows input, screen-reader speech and
expert workflow acceptance remain separate gates.
