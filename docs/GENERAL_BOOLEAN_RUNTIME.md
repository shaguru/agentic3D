# General Boolean runtime geometry

The core now provides editable meshes through `boolean_general_mesh`
and `boolean_general_mesh_result`, with cancellation-aware variants. These
functions execute the existing geometry kernel and its actual per-result
validation. They do not depend on caller-provided audit records or on changing
the older diagnostic publication/Apply flags.

## Calling contract

```rust
let result = boolean_general_mesh_result(
    &target_local_mesh,
    &tool_prepared_in_target_local_space,
    GeneralBooleanResultOperation::Difference,
    GeneralBooleanMeshCandidateLimits::default(),
)?;
let editable_mesh = result.mesh;
```

Both inputs are immutable closed solids in the same coordinate space. Faces
must satisfy the existing editable-mesh contract: planar, locally convex,
finite, consistently oriented. Global concavity, disconnected components and
nested cavity shells are allowed when they pass the bounded geometric checks.
Union and intersection use both operands symmetrically for set membership;
difference is ordered target minus tool. Source/material lineage remains
operand-specific.

The general backend output is triangulated. Every vertex and face receives a fresh ID, starting
at the target's `next_component_id`. Sources and their allocators remain
unchanged. The caller commits the returned mesh only inside its own successful
scene transaction; dependency graphs, object transforms, history, selections,
modifier state and material-table preparation are scene responsibilities.

`BooleanGeneralMeshResult` also returns the represented occupied volume and a
face-ID map retaining source operand, source face, source-triangle index,
fragment index and difference reversal. UV0 is already interpolated from the
original source triangles, with separate face corners preserving seams. Source
material slots are retained. The scene evaluator prepares a compatible material
table or remaps slots before evaluation. Output corner normals are cleared.

The basic `boolean_general_mesh` functions select the existing exact bounded box
backend only when both operands pass its geometry recognizer. That path keeps
the legacy output mesh bytes, quad topology, allocation order and bilinear UVs.
It uses the box algorithm's fixed work policy and accepts default general limits;
custom general caps reject explicitly. Dispatch never uses a general geometry
error as a fallback trigger. The lineage-returning `boolean_general_mesh_result`
functions always use the triangulated general backend.

## What a successful result has checked

- Both source solids: local editable validation, bounded global surface contact
  audit, closed oriented topology, disconnected-shell containment, and cavity
  winding.
- Source-bound construction: guarded transverse events, symbolic shared event
  identity, consistent source-edge segmentation, complete triangle fragments,
  and operation truth tables using bounded robust-predicate solid queries.
- Output geometry in f64 and represented f32: finite coordinates, closed edge
  incidence, connected vertex fans, prescribed-only triangle contacts, feature
  separation, no triangle reversal after conversion, and bounded work/memory
  accounting. Provenance is bound to fresh source reconstruction.
- The actual editable f32 `Mesh`: strict validation and fresh global
  surface/shell qualification after IDs and attributes are copied.

These are runtime engineering checks against the represented source geometry.
They do not constitute a formal enclosure of every upstream floating-point
construction error. Existing diagnostic `propagated_error_certified` and
`output_geometry_qualified` fields continue to describe that separate, unfinished
formal goal. Their historical publication/Apply plans remain diagnostic.

Unsupported coplanar area overlap, tangency, unresolved numerical contacts,
collapsed/insufficiently separated f32 features, empty results, work-limit
overruns, and cancellation return errors. There is no distance welding,
fragment dropping, or fallback to mesh concatenation. The established exact
axis-aligned box operation keeps its separate public contract.

## Classification repair

The finite-ray classifier previously stepped by four times the *opposite*
solid's diagonal. A sample far from a small solid could take that step into its
AABB, causing a false endpoint failure. The classifier now proves outside
membership directly when the sample lies beyond an outward-rounded AABB
expanded by its existing uncertainty bound. Near-surface samples retain the
same guarded distance and ray checks. This enables separated concave components
without relaxing contact tolerances.

The rounded rotated-prism result also exposed a mismatch between output and
source validation: the output audit proved eight triangle pairs disjoint using
a guarded 3D separating axis, while the final source audit called them ambiguous
from nearly coincident supporting planes. Both audits now share the same
represented-coordinate separation proof. Actual contacts retain the existing
robust-predicate and prescribed-topology requirements.

The focused fixtures are `boolean_general_runtime.rs` and
`boolean_general_rotated_source.rs`; broader source, event, fragment, output,
allocator, cancellation and legacy box suites remain required regressions.

## Native workflow acceptance

`ezee-app --smoke <capture.png> --smoke-boolean-modifier` exercises the actual
Boolean panel through egui pointer events, using independent imported OBJ
tetrahedra. Every installed hotkey profile runs union, intersection and
difference through Add/Validate/Cancel, settings drafts, failed and successful
Save, visibility/material checks, stack movement, and Apply through/Undo.
Moving the live cutter uses the editor's disposable dependency preview and GPU
geometry path before Cancel and commit. The smoke also checks journal replay,
CPU rendering and exported GLB volume after reimport.

Alongside the native capture it writes a `.boolean.json` acceptance report,
an editable `.boolean.ezee` project, `.boolean-command-log.json`,
`.boolean-render.png`, and `.boolean.glb`. These are generated artifacts;
their existence alone does not mean the smoke passed. The process must finish
successfully and the report must contain every expected profile/operation case.
