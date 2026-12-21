# Live Boolean modifier

The Boolean modifier evaluates a **Union**, **Intersection**, or ordered
**Difference (target − operand)** between two closed solids. The target keeps
its editable source mesh and references a separate, live operand object.
Changing the operand's source, modifier stack, shape animation, or evaluated
object transform changes the result when that frame is evaluated.

This is an engineering runtime feature. Each accepted result passes the
implemented geometry checks for the represented inputs and rounded output.
It does not claim a formal certificate covering every numerical error in the
original ideal geometry. Historical diagnostic proof/publication flags remain
false; callers cannot set those flags to authorize a result.

## Human workflow

1. Select the target object in Object mode.
2. Choose **Add Boolean modifier…**, or the **Add Boolean modifier** command
   from command search, to open the configuration.
3. Explicitly choose another object as the operand. Choices show stable IDs
   and names; hidden objects are included and marked **(hidden)**.
4. Choose Union, Intersection, or Difference. Difference removes the operand
   volume from the target; reversing the objects changes the result.
5. Choose **Target fallback** or an existing target material slot for faces
   supplied by the operand. Slot numbers are zero-based.
6. Optionally use **Validate** to evaluate a disposable candidate at the
   current frame, then choose **Add Boolean** to add one stack item.

The Add configuration initially has no operand, uses Difference, and uses
Target fallback. Add remains disabled until a distinct, existing operand is
chosen and other pending editors are finished. Configuration alone does not
modify the document or create an Undo step. A rejected Add retains its choices
and reports the command's error.

The operand is retained. Adding, editing, applying, or removing the modifier
does not automatically clone, delete, hide, or transform it. Use the ordinary
Hide command explicitly when only the result should be visible. A hidden
operand still contributes to the Boolean dependency evaluation.

## Settings, stack order, and pending drafts

The Boolean stack item exposes operand, operation, target material slot,
Enabled, Viewport, and Render. Changes remain a correctable settings draft
until **Apply settings** or Save. Each Apply is one transaction. **Cancel
settings** restores the original values without changing scene history.

**Validate settings** evaluates a disposable scene candidate and reports
vertex/face counts at the current frame. It checks both Viewport and Render
evaluation. Validation does not publish a replacement scene or alter source
meshes. The viewport retains the committed result until Apply or Save.

A pending settings draft participates in document dirty tracking, Save and
the existing native-editor/agent write guards. It captures project UUID,
revision, frame, target ID, stable modifier ID, and the original modifier.
A changed source or frame rejects a stale commit; edits remain available for
cancellation. Failed validation or Save retains the draft and source history.

**Move up** and **Move down** use the existing modifier reorder command.
**Remove** removes the stack item. **Apply through** evaluates the prefix
through this modifier for Viewport, writes that prefix into the target's
editable source mesh, and removes the applied prefix. The operand remains a
separate scene object. Stack actions are disabled while settings are pending.

Controls use named accessible buttons/checkboxes, labelled operand/operation/
material selectors, normal keyboard focus, and visible focus outlines.
Repeated Boolean toggles include the modifier name and ID in their accessible
labels. The same controls work with all hotkey profiles.

## Agent command contract

`protocol.compatibility.boolean_modifier` advertises the available production
command, operations, scene context, material policy, and dependency budgets.
The separate `general_boolean` compatibility entry describes the historical
diagnostic proof pipeline; its false proof gates do not control this command.

Use the normal revision-checked command transaction API. Add a modifier with:

```json
{
  "command": "modifier.add_boolean",
  "args": {
    "object_id": 1,
    "name": "Cutout",
    "operand_object_id": 2,
    "operation": "difference",
    "operand_material_slot": null
  }
}
```

`operation` accepts `union`, `intersection`, or `difference`.
`operand_material_slot` is optional; omitted or null means the target object's
fallback material. An integer must name an existing slot in the target's
material table. The command returns the existing `ModifierChanged` result
with the assigned stable modifier ID.

`modifier.set` replaces a complete typed modifier, preserving its ID:

```json
{
  "command": "modifier.set",
  "args": {
    "object_id": 1,
    "modifier": {
      "type": "boolean",
      "data": {
        "id": 1,
        "name": "Cutout",
        "operand_object_id": 2,
        "operation": "difference",
        "operand_material_slot": null,
        "enabled": true,
        "show_viewport": true,
        "show_render": true
      }
    }
  }
}
```

Use the returned ID when calling `modifier.move`, `modifier.remove`, or
`modifier.apply`. Ordinary project save/reopen and command history retain
the reference, operation, material policy, and toggles. UI pending drafts
must be committed or cancelled before a live agent can write the scene.

## Evaluation, provenance, and materials

The target enters the Boolean at its current stack position. The operand
uses its complete evaluated stack for the same evaluation target and frame.
The evaluator maps operand geometry into target-local space with the two
evaluated object transforms. Finite nonsingular transforms are required;
orientation changes from mirrored transforms are handled during conversion.

Target faces retain their source material slots. Every operand-supplied face
uses the explicit target slot or target fallback, including the exposed
interior boundary of Difference. The operand's own material table is not
copied into the target or changed. Existing source corner UVs are interpolated
according to face provenance. Derived corner normals are cleared so stale
authored normals do not describe newly cut topology.

The established axis-aligned box backend remains available for recognized
box inputs, retaining its quad and bilinear-UV behavior. General results use
triangles and barycentric UV interpolation. Result component IDs are fresh;
the committed target/operand source component IDs are not consumed during
evaluation. Applying a result intentionally creates new editable topology.

The scene evaluator owns dependency-aware cache keys. They include target
and operand stacks, transitive references, evaluated transforms, frame,
evaluation target, and the target material-slot table. An object-only
evaluation cache cannot authorize a live scene-dependent Boolean result.

Object transform drafts use a cached disposable scene so moving either the
target or cutter reevaluates dependent results before release. This preview
uses the same transform command as the eventual commit, including evaluated
Auto-key poses and selected-object Move/Rotate/Scale deltas. Idle Auto-key does
not create a candidate. Cancellation discards the candidate without changing
source history. A failed candidate reports its error and displays committed
geometry until the draft is corrected; the old matrix-only preview cannot
substitute a misleading result.

## Supported geometry and explicit rejection

Both effective inputs must be closed, consistently oriented solid geometry
that passes source qualification. Open planes, invalid manifold topology,
self-intersections, nonfinite values, singular object transforms, ambiguous
classification, unsupported contacts, nonpositive/empty output, and work-limit
overruns report an error. Arbitrary coplanar overlaps, tangent contacts, and
precision-sensitive cases can be rejected; there is no unconditional promise
that any two renderable meshes can be combined.

When both operands are recognized axis-aligned boxes, the existing exact box
backend preserves its quad topology, IDs and UV behavior, including supported
coplanar overlaps. General outputs are triangulated. Freeze preserves live cuts
using editable coordinate XForms; topology-sensitive suffixes on the target or
transitive consumers require applying that suffix first. See
[Freeze and Reset](TRANSFORM_FREEZE_RESET.md) for the precise limitations.

The general path checks its actual output, including source provenance,
closed topology, shell containment, finite coordinates, embedding and
self-intersection checks, feature separation, triangle orientation, binary32
round-trip checks, and qualification of the represented rounded solid.
Positive occupied volume and nonempty output are required. Source and output
budgets fail explicitly instead of publishing an unchecked partial result.
The default candidate geometry allowance is 512 MiB of weighted geometry;
it is not a process-memory ceiling or a latency guarantee.

Every authored Boolean reference counts toward graph validation, including
disabled and target-hidden modifiers. Self references, missing operands,
cycles, more than 4,096 references, or dependency depth above 64 reject before
recursive geometry evaluation. Hiding an object changes display visibility,
while its role as an operand remains active. Deleting a referenced operand
requires removing or changing the reference first. For example, if object 1
uses 2 and 2 uses 3, making 3 use 2 reports `Boolean dependency cycle: 2 -> 3 -> 2`.
The error lists only the closed loop. Change or remove one of the listed operand
references to break it; a rejected command leaves the scene and journal intact.

These checks apply to represented geometry at the evaluated frame. Animation
can move a valid pair into an unsupported contact at a different frame;
evaluation then reports an error rather than substituting stale geometry.
Complex operations evaluate synchronously on the current command path, so
large validated inputs can still take noticeable time.

## Verification

Native panel tests cover explicit operand selection, hidden operands,
self/missing references and invalid target slots, all three operations,
source/operand preservation, disposable validation, correctable settings,
failed Save retention, stale source/frame/modifier guards, configuration
reset, and one-step Undo/Redo. The integrating task runs these with the shared
core Boolean and native build checks and reports their results.

The older diagnostic Boolean candidates and publication/apply-plan records
remain diagnostic interfaces with their original false formal-proof gates.
The live modifier uses fresh per-result runtime checks. Its availability does
not silently change those older records into a formal certificate.
