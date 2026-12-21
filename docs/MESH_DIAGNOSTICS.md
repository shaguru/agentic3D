# Mesh diagnostics

Use **Mesh diagnostics…** in the selected object's Properties, or search for
**Mesh diagnostics** with F3. The same action appears in the viewport context
menu for all three keymap presets. It has no default shortcut.

The window reports committed geometry. Choose **Source cage**, **Viewport**, or
**Render**. Source inspects the basis cage before shape keys and modifiers;
evaluated targets use the current frame and their own modifier visibility and
subdivision levels. Pending numeric/gizmo previews are not included. A report
refreshes when the project, revision, selected object, target, or frame changes.

**Select affected components** highlights a source finding through the normal
undoable selection command. Resolve pending drafts and document dialogs first.
Evaluated findings have derived IDs and cannot select source components.
**Copy report JSON** copies the complete report; the UI displays the first 200
findings. Diagnostic reads do not change geometry, selection, revision, undo,
allocation watermarks, or the command journal. They do not repair geometry.

The editable-versus-renderable acceptance and refusal policy is recorded in
[decision 0050](decisions/0050-topology-acceptance-policy.md). Diagnostics are
evidence for choosing a supported operation; they do not authorize a command
that the operation-specific validator rejects.

## Automation

```python
report = app.mesh_diagnostics(object_id)
render_report = app.mesh_diagnostics(object_id, target="render", frame=10)
preflight = app.mesh_diagnostics(mesh=raw_mesh_dict)
```

JSON-RPC uses `mesh.diagnostics`; MCP uses `ezee_diagnostics`. Supply exactly
one of `object_id` or `mesh`. A raw mesh uses Source and accepts no frame.
Source object queries likewise accept no frame. Viewport/Render default to the
document's current frame and use the normal finite-frame validation. Unknown
fields and ambiguous sources fail without changing the document. Missing
objects and modifier evaluation failures use the existing structured errors.

`protocol.describe` publishes `mesh_diagnostics_input_schema` and
`mesh_diagnostics_output_schema`; MCP uses these schemas directly. This read
query leaves the 52 mutation commands and native schema 12 unchanged.

```powershell
.\ezee.exe diagnostics project.ezee
.\ezee.exe diagnostics project.ezee 1 --json
.\ezee.exe diagnose-mesh examples/mesh-fixtures/non-manifold-edge.json
.\ezee.exe diagnose-mesh examples/mesh-fixtures/open-box.json --json
```

Project diagnostics reports all objects, or one explicit object ID, using
Source. JSON project output is an array of response objects. Raw mesh JSON
output is the inner diagnostic report. Without `--json`, the CLI prints a human
report with suggestions and affected IDs. Invalid *geometry* still produces a
successful report: inspect its validity flags. Invalid JSON, missing files,
missing objects, and unsupported projects return a nonzero exit code. Use the
raw-mesh path to inspect rejected input: ordinary project opening still rejects
invalid mesh data.

## Report contract

`report_version` is 1. `valid_editable` exactly reflects `Mesh::validate()`;
`valid_renderable` exactly reflects `Mesh::validate_renderable()`. A non-planar
convex face may render while planar inset/extrude/bevel/loop-cut tools reject
it. This is reported as a `non_planar_face` warning with a flattening suggestion.
Validity does not promise that every tool's additional requirements are met.
For example, an open box is valid but a closed-manifold bevel can reject it.

Each finding has `severity`, stable `code`, human `message`, `suggestion`, and
sorted affected `vertex_ids`, canonical `edges`, and `face_ids` when relevant.
Empty ID lists are omitted. Findings sort by code, IDs, and message and do not
depend on hash iteration order. Statistics describe the raw inventory; on
invalid input the triangle count is the candidate fan count, not a successful
render extraction.

| Codes | Meaning |
|---|---|
| `boundary_edge`, `isolated_vertex`, `empty_mesh` | Valid warning states; boundary edges have one incident polygon. |
| `non_planar_face` | A renderable face can still be unsuitable for planar modeling tools. |
| `degenerate_face`, `collinear_corner`, `concave_face` | Zero area or unsupported polygon shape/winding, including local self-intersection. |
| `non_manifold_edge`, `non_manifold_vertex`, `inconsistent_winding` | Too many edge incidences, disconnected vertex fans, or shared edges traversed in the same direction. |
| `zero_component_id`, `duplicate_vertex_id`, `duplicate_face_id`, `duplicate_component_id`, `allocator_reuse` | Invalid identity or allocation state. |
| `missing_vertex`, `duplicate_face_corner`, `face_too_small`, `non_finite_vertex` | Invalid polygon references or vertex coordinates. |
| `stale_uv_face`, `uv_corner_count`, `invalid_uv` | UV records do not match face corners or the supported finite range. |
| `stale_corner_normals`, `corner_normal_count`, `invalid_corner_normals` | Stored corner normal records are stale, incomplete, non-finite, or zero. |
| `validation_failed` | A conservative fallback if the authoritative validator finds a failure not yet classified. |

`global_intersections_checked` is false. Intersections between distant faces,
watertight volume/orientation analysis, geometric overlap repair, and automatic
cleanup are future work. Vertex fans and edge incidence are topological tests;
coincident positions with distinct IDs are not merged or repaired.

The implementation derives adjacency and collects findings, then uses the
existing validators for authoritative validity flags. It intentionally runs
on demand and caches native reports outside scene content. Face geometry and
the current validators still contain linear vertex lookups and per-polygon
convexity checks; this is not a large-scene performance claim. Use the benchmark
script to measure actual workloads before introducing caches or indexes.

```powershell
python tools/benchmark_diagnostics.py --binary target/release/ezee.exe --copies 128
```

The 2026-10-27 Windows release run measured a median of 15.45 ms for 1,024
vertices / 768 faces over five SDK round trips (range 14.08–15.82 ms), excluding
service startup. The complete measurements are in
`artifacts/diagnostics-benchmark.json`; larger workloads need separate profiling.

## Reproducible fixtures

`examples/mesh-fixtures/` contains original MIT-licensed raw mesh JSON for a
triangle, convex ngon, five-edge pole, open box, degenerate face, non-manifold
edge, and bow-tie vertex. Valid fixtures can be submitted to `scene.import_data`;
invalid fixtures are for preflight diagnostics and rejection tests.

Core and Python tests compare validity to the existing validator, verify IDs,
collect multiple independent failures, compare raw/CLI/RPC reports, check JSON
schemas, and prove read-only state/journal behavior. Native tests cover report
refresh, source finding selection, and draft/evaluated-ID guards.

```powershell
.\ezee-app.exe --smoke artifacts/native-diagnostics.png --smoke-diagnostics
```

The fixture opens an uncapped cube, checks four boundary warnings and unchanged
document state, and captures the actual native diagnostics window.
