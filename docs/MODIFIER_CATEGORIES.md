# Modifier categories

Status: discovery metadata and native picker implemented in source. Integrated
build, native workflow, and package verification are recorded separately by the
coordinator; this document does not preclaim those results. Category discovery
does not change evaluation, saved modifier instances, or stack order.

EZEE shows a small, familiar Add Modifier picker grouped by purpose. A
modifier has one primary category; searchable aliases can help Max, Blender,
and Maya users find it. Categories describe what a modifier does. They never
sort an existing stack or prescribe an evaluation order.

## Current inventory

The `Modifier` enum has nine wire types. Ten `modifier.add_*` commands create
them because the basic and options Bevel commands both create `bevel`.
`modifier.set`, `modifier.remove`, `modifier.move`, and `modifier.apply` are
shared stack commands. The public registry currently gives all 14 commands
the broad `category: "modifier"` for compatibility and adds purpose categories
through each command's `modifier_metadata` object.

The native Properties panel uses **Add Modifier…**, with the nine types grouped
by category. Selected-component Bevel is an additional creation route. It is
the same modifier type, not a tenth type. Boolean and Simple Deform retain
dedicated controls, and XForm retains its transform editor. User labels and wire
IDs differ deliberately: XForm is the `transform` type, and Bend/Twist/Taper
are modes of `simple_deform`.

Existing registry details resolved by the runtime integration:

- Shared Set/Remove/Move/Apply documentation points to anchors in this
  taxonomy document, so clients can discover stack scope and category metadata
  from the same registry entry.
- Runtime `modifier_metadata` now publishes scope, purpose category, modifier
  type, taxonomy version, and a stable documentation ID for every modifier
  command. Native action discovery exposes `ui.add_boolean`; the other add
  buttons remain panel routes rather than invented action endpoints.
- Generated Python/reference surfaces must be regenerated and verified against
  the final integrated runtime registry, including bounded Simple Deform fields.

## Native picker workflow

Choose **Add Modifier…**, then click a modifier or type its name. Search ignores
case and repeated whitespace; all words must match. Category names, wire type
names, and familiar aliases are searchable: `geometry chamfer`, `shell`,
`TurboSmooth`, `deformation twist`, `xform`, and `difference` are examples.
Only nonempty category groups appear, and Bevel appears once.

The picker gives initial keyboard focus to the named **Search modifiers**
field. Enter in that field chooses the first displayed result; no matches
leave the picker open without adding anything. Down or Up from Search focuses
the first or last displayed result. Tab and Shift+Tab use normal keyboard
focus traversal; Enter or Space activates a focused result. Escape closes the
picker and returns focus to **Add modifier menu**. The Enter used to open the
picker cannot also choose Bevel. Closing and reopening clears the search.

Each result has an actionable accessible name, such as **Add Solidify
modifier**, and uses the shared visible keyboard-focus outline. Hover help
shows its category and aliases. Disabled creation or loss of application focus
closes an open picker; these paths cannot return a creation request. Future or
inconsistent modifier metadata appears as unavailable instead of being guessed
into a category. Stack-only Apply never appears as an addable type.

The module returns a typed choice to the editor. Existing creation validation,
history, draft ownership, per-type settings, and Boolean operand selection
remain the editor's responsibility. Opening or searching the picker does not
execute a command, create history, or alter live modifiers.

Focused tests cover exact core type coverage, Bevel deduplication, stable
grouping, aliases and category search, unknown/conflicting metadata, keyboard
opening/search/selection/cancellation, accessible names, and disabled/no-match
paths. These synthetic egui/AccessKit tests do not establish real Windows
pointer/keyboard or NVDA/Narrator acceptance.

## Category catalog

The IDs, ordering keys, and explicit documentation anchors below are stable.
Labels may be translated; clients must compare IDs, never translated text.
The menu order is Geometry, Deformation, Transform, Normals/Surface, Boolean,
Output. Reserve gaps between numeric ordering keys for future entries.

<a id="modifier-category-geometry"></a>
### Geometry

ID `geometry`, order `10`. Changes topology, generates copies, or constructs a
surface. Current types: Bevel, Mirror, Array, Solidify, Subdivision. Mirror and
Array belong here because they generate geometry even though their settings
contain transforms. Subdivision belongs here because it creates topology as
well as smoothing the surface.

<a id="modifier-category-deformation"></a>
### Deformation

ID `deformation`, order `20`. Changes vertex positions using an authored
deformation field while retaining source connectivity. Current type: Simple
Deform, with Bend, Twist, and Taper modes. Shape keys are evaluated before
modifiers and remain animation data; they are not silently recast as this
modifier type. Future skinning/lattice tools need their own explicit types.

<a id="modifier-category-transform"></a>
### Transform

ID `transform`, order `30`. Applies an affine transform at a specific stack
position. Current type: XForm, wire ID `transform`. Object TRS, Reset
Transforms, and component transforms remain separate commands. Freeze
Transforms can create a final XForm but retains its `scene.*` command identity.

<a id="modifier-category-normals-surface"></a>
### Normals/Surface

ID `normals_surface`, order `40`. Changes authored shading/normal data rather
than building geometry. Current type: Weighted Normal. Materials, texture
assets, and render settings remain in their own workflows. Do not imply that
all topology-changing operations preserve custom corner normals.

<a id="modifier-category-boolean"></a>
### Boolean

ID `boolean`, order `50`. Combines a target and referenced operand using
union, intersection, or ordered difference. Current type: Boolean. Keep the
operation and operand visible in each stack item; category membership does
not imply that every contact/topology is supported. Preserve qualification,
acyclic-reference, material-slot, and failure contracts in
[Boolean modeling](MODELING_BOOLEAN.md).

<a id="modifier-category-output"></a>
### Output

ID `output`, order `60`. Reserved for explicit baking/output operations.
There is currently no serializable Output modifier type. `modifier.apply`
belongs here as a stack operation: it evaluates an explicit prefix for the
chosen target, replaces the source mesh with that result, and removes that
prefix. Hide an empty Output section in the Add Modifier menu; expose Apply
through the stack's actions. Rendering/export commands are not modifier
creation commands and are outside this inventory.

## Exact command ownership

Each `modifier.*` scene command occurs exactly once in the machine-readable
table below. Creation commands have `scope: "type"`, one type, and one
category. Shared Set/Remove/Move use `scope: "stack"`, `category: null`, and
`modifier_type: null`: replacing or moving a Boolean is not a Geometry
operation merely because it shares an API with Bevel. Apply uses
`scope: "stack"`, `category: "output"`, and no single modifier type.

The `docs_id` values are stable IDs within this document. `registry_docs`
records the current primary registry link exactly, including any fragment;
it is an audited compatibility value, not an assertion that every existing
link has ideal scope. A registry documentation change must update this table
in the same change. Each target file and fragment must resolve.

<a id="modifier-type-bevel"></a>
<a id="modifier-command-add-bevel"></a>
<a id="modifier-command-add-bevel-options"></a>
- Bevel: `modifier.add_bevel`, `modifier.add_bevel_options` → Geometry.
  One type, two creation contracts; selection masks are settings.

<a id="modifier-type-mirror"></a>
<a id="modifier-command-add-mirror"></a>
- Mirror: `modifier.add_mirror` → Geometry.

<a id="modifier-type-array"></a>
<a id="modifier-command-add-array"></a>
- Array: `modifier.add_array` → Geometry.

<a id="modifier-type-solidify"></a>
<a id="modifier-command-add-solidify"></a>
- Solidify: `modifier.add_solidify` → Geometry.

<a id="modifier-type-subdivision"></a>
<a id="modifier-command-add-subdivision"></a>
- Subdivision: `modifier.add_subdivision` → Geometry.

<a id="modifier-type-simple-deform"></a>
<a id="modifier-command-add-simple-deform"></a>
- Simple Deform: `modifier.add_simple_deform` → Deformation.

<a id="modifier-type-transform"></a>
<a id="modifier-command-add-transform"></a>
- XForm: `modifier.add_transform` → Transform.

<a id="modifier-type-weighted-normal"></a>
<a id="modifier-command-add-weighted-normal"></a>
- Weighted Normal: `modifier.add_weighted_normal` → Normals/Surface.

<a id="modifier-type-boolean"></a>
<a id="modifier-command-add-boolean"></a>
- Boolean: `modifier.add_boolean` → Boolean.

<a id="modifier-command-set"></a>
- `modifier.set`: shared stack replacement; category is null.

<a id="modifier-command-remove"></a>
- `modifier.remove`: shared stack deletion; category is null.

<a id="modifier-command-move"></a>
- `modifier.move`: shared stack reordering; category is null.

<a id="modifier-command-apply"></a>
- `modifier.apply`: shared stack prefix bake → Output.

<!-- modifier-category-manifest:start -->
```json
{
  "version": 1,
  "registry_category": "modifier",
  "categories": [
    {"id": "geometry", "label": "Geometry", "order": 10, "docs_id": "modifier-category-geometry"},
    {"id": "deformation", "label": "Deformation", "order": 20, "docs_id": "modifier-category-deformation"},
    {"id": "transform", "label": "Transform", "order": 30, "docs_id": "modifier-category-transform"},
    {"id": "normals_surface", "label": "Normals/Surface", "order": 40, "docs_id": "modifier-category-normals-surface"},
    {"id": "boolean", "label": "Boolean", "order": 50, "docs_id": "modifier-category-boolean"},
    {"id": "output", "label": "Output", "order": 60, "docs_id": "modifier-category-output"}
  ],
  "types": [
    {"id": "bevel", "label": "Bevel", "category": "geometry", "order": 10, "docs_id": "modifier-type-bevel"},
    {"id": "mirror", "label": "Mirror", "category": "geometry", "order": 20, "docs_id": "modifier-type-mirror"},
    {"id": "array", "label": "Array", "category": "geometry", "order": 30, "docs_id": "modifier-type-array"},
    {"id": "solidify", "label": "Solidify", "category": "geometry", "order": 40, "docs_id": "modifier-type-solidify"},
    {"id": "subdivision", "label": "Subdivision", "category": "geometry", "order": 50, "docs_id": "modifier-type-subdivision"},
    {"id": "simple_deform", "label": "Simple Deform", "category": "deformation", "order": 10, "docs_id": "modifier-type-simple-deform"},
    {"id": "transform", "label": "XForm", "category": "transform", "order": 10, "docs_id": "modifier-type-transform"},
    {"id": "weighted_normal", "label": "Weighted Normal", "category": "normals_surface", "order": 10, "docs_id": "modifier-type-weighted-normal"},
    {"id": "boolean", "label": "Boolean", "category": "boolean", "order": 10, "docs_id": "modifier-type-boolean"}
  ],
  "commands": [
    {"name": "modifier.add_bevel", "scope": "type", "category": "geometry", "modifier_type": "bevel", "docs_id": "modifier-command-add-bevel", "registry_docs": "docs/MODELING_BEVEL.md"},
    {"name": "modifier.add_bevel_options", "scope": "type", "category": "geometry", "modifier_type": "bevel", "docs_id": "modifier-command-add-bevel-options", "registry_docs": "docs/MODELING_BEVEL.md"},
    {"name": "modifier.add_mirror", "scope": "type", "category": "geometry", "modifier_type": "mirror", "docs_id": "modifier-command-add-mirror", "registry_docs": "docs/MODELING_MODIFIERS.md"},
    {"name": "modifier.add_array", "scope": "type", "category": "geometry", "modifier_type": "array", "docs_id": "modifier-command-add-array", "registry_docs": "docs/MODELING_MODIFIERS.md"},
    {"name": "modifier.add_solidify", "scope": "type", "category": "geometry", "modifier_type": "solidify", "docs_id": "modifier-command-add-solidify", "registry_docs": "docs/MODELING_MODIFIERS.md"},
    {"name": "modifier.add_subdivision", "scope": "type", "category": "geometry", "modifier_type": "subdivision", "docs_id": "modifier-command-add-subdivision", "registry_docs": "docs/MODELING_MODIFIERS.md"},
    {"name": "modifier.add_weighted_normal", "scope": "type", "category": "normals_surface", "modifier_type": "weighted_normal", "docs_id": "modifier-command-add-weighted-normal", "registry_docs": "docs/MODELING_MODIFIERS.md"},
    {"name": "modifier.add_transform", "scope": "type", "category": "transform", "modifier_type": "transform", "docs_id": "modifier-command-add-transform", "registry_docs": "docs/TRANSFORM_FREEZE_RESET.md"},
    {"name": "modifier.add_simple_deform", "scope": "type", "category": "deformation", "modifier_type": "simple_deform", "docs_id": "modifier-command-add-simple-deform", "registry_docs": "docs/SIMPLE_DEFORM.md"},
    {"name": "modifier.add_boolean", "scope": "type", "category": "boolean", "modifier_type": "boolean", "docs_id": "modifier-command-add-boolean", "registry_docs": "docs/MODELING_BOOLEAN.md"},
    {"name": "modifier.set", "scope": "stack", "category": null, "modifier_type": null, "docs_id": "modifier-command-set", "registry_docs": "docs/MODIFIER_CATEGORIES.md#modifier-command-set"},
    {"name": "modifier.remove", "scope": "stack", "category": null, "modifier_type": null, "docs_id": "modifier-command-remove", "registry_docs": "docs/MODIFIER_CATEGORIES.md#modifier-command-remove"},
    {"name": "modifier.move", "scope": "stack", "category": null, "modifier_type": null, "docs_id": "modifier-command-move", "registry_docs": "docs/MODIFIER_CATEGORIES.md#modifier-command-move"},
    {"name": "modifier.apply", "scope": "stack", "category": "output", "modifier_type": null, "docs_id": "modifier-command-apply", "registry_docs": "docs/MODIFIER_CATEGORIES.md#modifier-command-apply"}
  ]
}
```
<!-- modifier-category-manifest:end -->

## Runtime metadata contract

Keep today's broad registry `category: "modifier"` for existing consumers.
Add an optional `modifier_metadata` object to each modifier command instead
of repurposing that field. The initial shape is:

```json
{
  "taxonomy_version": 1,
  "scope": "type",
  "category": "geometry",
  "modifier_type": "bevel",
  "docs_id": "modifier-command-add-bevel"
}
```

For stack controls, preserve explicit JSON nulls from the ownership table.
Omitted metadata means an older registry, not an unknown default category.
Future discovery can expose a versioned category/type catalog containing the
IDs, labels, ordering keys, and documentation references from this document.
Category IDs and wire type tags must survive renames and translations.
Only add categories/types after assigning stable IDs and documenting their
scope; an unknown ID must remain visible as unsupported instead of being
silently classified by substring.

Future descriptor metadata should also publish the implementation's actual
topology policy, input domain, frame/property-animation support, parameter
schema, output/provenance policy, and dependencies. Do not infer those facts
from a category. A Boolean can invalidate, a geometry modifier can create new
component IDs, and a topology-preserving deformation can still reject a
singular mapping. Existing per-command schemas/contexts remain authoritative.

Human menu membership and agent discovery consume the same core command
metadata. The current native module has a small presentation table for labels,
aliases, documentation IDs, and order; it does not duplicate category membership.
Its exhaustive coverage test fails if the core adds a type without native
presentation support. A future shared descriptor catalog can replace that
presentation table. The Add menu uses category order, then type order, then
stable ID as a tie-breaker.
Search finds both canonical labels and aliases such as Chamfer/Bevel,
Shell/Solidify, TurboSmooth/Subdivision, and XForm/Transform without changing
wire IDs. Aliases do not promise full behavioral equivalence with other DCCs.
Show Bevel once and choose its creation contract from the parameter set;
never turn the two Bevel commands into two indistinguishable menu entries.

## Stack order, visibility, and Apply

- Display stack items in their stored evaluation order, source to result,
  with clear index/direction. Add appends. `modifier.move` explicitly moves
  the stable modifier ID to an index; categories never regroup live items.
- Shape-key evaluation precedes the modifier stack. Frame/property sampling,
  object-local coordinates, and the final object transform retain the current
  evaluator's semantics. Boolean evaluation is scene-aware and follows its
  validated dependency graph, rather than treating its operand as a local
  parameter blob.
- Every current type has independent `enabled`, `show_viewport`, and
  `show_render`. A modifier is active for a target when enabled and that
  target flag is true. Muting does not remove or reorder it. Selecting a
  category filter must not alter any of these values.
- Retain independent Subdivision viewport/render levels. A category label is
  not permission to substitute viewport geometry for final output. Read-only
  evaluation and export/render must choose their documented target.
- Apply is an explicit, undoable transaction, not merely hiding a modifier.
  It bakes the prefix through the chosen stable ID at the current frame for
  an explicit viewport/render target and removes that prefix. Even muted or
  target-hidden prefix entries are removed. Validate downstream geometry,
  shape-key/topology restrictions, and animated-prefix rejection before
  committing. Preserve the current exact failure/selection/result contract.
- Normal handling depends on each evaluator. XForm and Simple Deform handle
  authored normals; Weighted Normal produces per-corner shading data. Other
  evaluators can clear/rebuild normals. A new menu must preserve those
  existing policies rather than advertise a new universal preservation rule.

## Migration checklist

- [x] Adopt these six category IDs, stable type IDs, and stack
      exceptions. Keep the machine table and explanatory prose consistent.
- [ ] Add category/type descriptors in the core and test exhaustive coverage
      against the `Modifier` enum and command declarations. Avoid a second
      permanent hand-maintained mapping in UI/Python.
- [x] Add optional command metadata through the shared runtime registry;
      preserve command names, versioned argument schemas, permissions,
      revision checks, dry-run, undo, and result contracts.
- [ ] Publish a shared versioned category/type presentation catalog through
      discovery to replace the native-only labels/aliases/order table.
- [x] Define the shared-stack documentation and update all four registry
      links plus this ownership table together.
- [ ] Regenerate and verify references/APIs against the integrated runtime.
- [x] Make native Add and search consume core category metadata; preserve familiar
      aliases, visible help, accessible labels, numeric controls, and actual
      stack order. Display Output only where it has an action.
- [ ] Run this inventory audit against the newly built CLI, then enable
      `--require-metadata` once all modifier commands publish the contract.
- [ ] Verify unchanged projects/command logs reopen with identical ordering,
      IDs, parameters, visibility, target/frame results, undo/redo, and failure
      behavior. This is discovery/UI metadata: no scene-schema migration or
      category fields in saved modifier instances are required.
- [ ] Verify human and agent workflows for each type, including target-hidden
      Apply prefixes, reordering, animated settings, and Boolean dependencies.

## Audit usage and limits

Run from the repository root with an explicitly selected build or snapshot:

```powershell
python tools/audit_modifier_categories.py --cli .\ezee.exe
python tools/audit_modifier_categories.py --registry .\registry.json --report .\audit.json
python tools/audit_modifier_categories.py --cli .\ezee.exe --require-metadata
python tools/audit_modifier_categories.py --self-test
```

The tool invokes only `<cli> registry --json`; it never builds, opens the
editor, or edits a scene. It reads the machine table in this document and
fails on unknown, duplicate, or missing modifier commands/types/categories,
invalid ownership, unused type declarations, mismatched documentation links,
unresolved documentation fragments, missing documentation
IDs/targets, malformed JSON, or inconsistent runtime metadata if supplied.
Both public `entries` and command-only `commands` registry JSON are accepted.
Non-modifier commands and native-action wrappers remain outside the category
inventory. A successful report includes complete command assignments and
separate stack exceptions, not only counts.

`--self-test` exercises 17 valid/invalid fixtures, including combined and
command-only registry documents, strict/legacy metadata, duplicate/missing/
unknown commands, malformed metadata, unsupported taxonomy versions, explicit
null stack fields, malformed ownership values, and documentation fragments.

Legacy registries pass inventory coverage with an explicit warning that
runtime metadata is absent. `--require-metadata` makes its absence a failure.
Supplied metadata must always use taxonomy version 1 and all four ownership
fields; stack nulls must be explicit even when legacy metadata is otherwise
optional.
The audit does not inspect or prove evaluator behavior, native menu layout,
screen-reader support, geometry correctness, complete `Modifier` enum parity,
or whether a supplied binary matches the latest source. A stale binary
missing a documented modifier command fails; callers must identify the
binary/snapshot they are auditing.
