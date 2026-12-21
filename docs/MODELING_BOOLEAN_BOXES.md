# Box Boolean operations

The development editor and agent API support union, intersection, and ordered
difference for two exact axis-aligned box solids. Each input must have eight
corner vertices and six outward quad faces. This is the first intersecting
solid implementation; arbitrary meshes, rotated boxes, and a Boolean modifier
remain roadmap work.

In the native Operations panel, choose **Box union**, **Box intersection**, or
**Box difference**, then choose the target and operand. Preview uses a disposable
scene. Apply keeps the target object, removes the operand, clears component
selection, and creates one undo step. Cancel leaves committed content intact.
Difference subtracts the operand from the target, so operand order matters.

Position or resize the source boxes by transforming all eight vertices in
component mode. Object transforms must be identity. Inputs must share material
assignments and have no modifiers, shape keys, or animation. These conditions
are checked before mutation; unsupported inputs report an error.

## Agent command

`mesh.boolean_boxes` is a version-1 scene command. CLI `run`, JSON-RPC
`command.execute`, Python sync/async clients, and MCP `ezee_execute` share the
same command engine. Discover its full schema with:

```text
ezee commands mesh.boolean_boxes --json
```

```python
result = app.commands.mesh_boolean_boxes(
    target_object_id=target,
    operand_object_id=operand,
    operation="difference",
)
```

The result is `BooleanBoxesApplied`, containing the operation, retained and
removed object IDs, mesh bounds/counts/signed volume, effective tolerance,
source operand/face provenance for every output face, and an explicit
`corner_normals_cleared` flag. A dry-run predicts the same result without
changing revision, allocations, selection, history, or journal. Stale revisions
use the existing optimistic guard. Native drafts use the existing `ui_busy`
guard.

## Geometry and attributes

The kernel constructs the bounded cell arrangement defined by both boxes'
planes, classifies occupied cells, removes internal faces, and shares vertices
across exposed quad faces. It validates the final editable mesh and closed
edge incidence. Output faces can remain subdivided at source boundary planes;
counts need not equal a minimal six-face box, even when the overall shape is
rectangular. IDs are deterministic and fresh from the target's allocator.
Generated shapes with extra vertices or faces cannot be reused as box operands;
the input contract still requires the original eight-corner, six-quad shape.

Material-slot indices follow source-face provenance. UV0 is interpolated from
each source quad, including reversed cut faces. Corner normals are cleared so
new corners cannot retain stale source normals. When both operands provide a
coincident outward boundary, left/target provenance wins deterministically.

Nested boxes, disconnected union/difference results, and cavities are handled
within the box-only contract. Cavity faces reverse the operand winding. Empty
results return `invalid_argument`; neither object is deleted. Touching and
near-contact inputs reject, while exact shared boundary planes in a volumetric
overlap are supported. Distinct source planes within the reported tolerance
reject rather than silently merging. The existing
`mesh.boolean_union_disjoint` contract remains available for separated general
closed meshes.

Generalized CSG, long-running fuzz/sanitizer qualification, real Windows input,
screen-reader review, and public-alpha acceptance remain open.

## Comparison project

Run `python examples/boolean_boxes_model.py --binary target/release/ezee.exe`
with `PYTHONPATH=python`. It creates three side-by-side results, a source project
with the six original boxes, a command journal, and a CPU raytraced PNG.
The development package includes `START_BOOLEAN_BOXES_DEMO.cmd` to inspect the
results and `START_BOOLEAN_BOXES_SOURCE.cmd` to try the operations yourself.
