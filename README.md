# EZEE 3D

[Open a starter scene](assets/samples/README.md): edit a beveled enclosure or scrub an animated twist column. Each includes a saved camera, PBR materials and a rendered reference.

The current source milestone adds [live Boolean modifiers](docs/MODELING_BOOLEAN.md),
[edge Move snapping](docs/EDGE_SNAPPING.md), and
[saved snapping preferences](docs/SNAP_PREFERENCES.md). These extend
[native glTF/GLB export](docs/NATIVE_EXPORT.md),
[absolute grid snapping](docs/GRID_SNAPPING.md), and
[editable additive morph import](docs/GLTF_MORPH_IMPORT.md). These extend
[GLB export](docs/INTERCHANGE.md),
[scene-linear EXR output](docs/RENDERING.md), and
[vertex snapping for Move](docs/VERTEX_SNAPPING.md). These join GLB import,
[selective transform Freeze/Reset](docs/TRANSFORM_FREEZE_RESET.md),
[Repeat Last Operation](docs/REPEAT_LAST_OPERATION.md) with Shift+R,
intersecting Knife cuts, planar Move handles, explicit OBJ coordinate conversion,
conformal UV unwrap, timeline editing, background rendering and depth of field.
The shared Rust command engine exposes document workflows to the native editor
and generated Python/CLI/MCP API. See [current progress](docs/PROGRESS.md) for
validation and remaining roadmap work.

Portable builds record their exact binary hashes, schema, and registry in
`BUILD_INFO.json`; the adjacent ZIP checksum identifies each archive. See
[current progress](docs/PROGRESS.md) for
the latest package verification record.

EZEE 3D is a focused, familiar, scriptable 3D modeler for humans and agents.
The project is in an early development slice, not an alpha release.

The workspace implements one shared command engine across:

- ezee-core: versioned scene, validated polygon topology, object transforms,
  vertex/edge/face selection, component deletion, extrusion, inset, quad loop cut,
  boundary-loop bridge with spans/twist/taper and deterministic weld,
  bounded 1–16 segment/profile all-edge and selected-edge bevel, connected selected-edge runs, and one-segment selected-vertex bevel,
  non-destructive Bevel, Mirror, Array, Solidify, Boolean, and Catmull-Clark Subdivision stacks with explicit edge/vertex masks, object-local axes, materials, transactions, revision guards,
  undo/redo, deterministic digests, native project files, UV0, and
  project-relative base-color textures, ordered material slots with per-face
  assignments, source-component Move/Rotate/Scale in
  local/world space with pivots, and frame-aware transform/shape-key animation.
- ezee: headless CLI and line-delimited JSON-RPC service for automation.
- ezee-app: native egui/wgpu viewport with grid navigation, vertex/face/edge picking,
  numeric transform/modeling controls, PBR/texture preview, Max/Blender/Maya profiles,
  Frame All, named axis/Camera/User views, perspective/orthographic projection,
  an F3 searchable action palette, and an opt-in live-document agent bridge.
- Component selection includes visible-only or select-through box and lasso gestures,
  All/None/Invert/Grow/Shrink/Linked, and edge Boundary/Loop/Ring operations.
  Native controls and Python/CLI/MCP share the stable source-ID command path.
- Fill holes caps selected planar boundary loops, including concave caps;
  Triangulate faces preserves source corner UVs, normals, and material slots.
  Both use the native preview/Apply/Cancel panel and shared agent commands.
- Knife / Cut joins explicit source-boundary vertices or edge fractions across
  convex planar faces. Noncrossing paths and shared-endpoint fans preserve
  per-face attributes and split incident neighbors without T junctions. Native
  pointer/numeric previews and Python/CLI/MCP use the same atomic command.
  See [Knife / Cut](docs/MODELING_KNIFE.md) for the bounded geometry contract.
- Selected-edge Connect splits only explicitly selected interior/boundary edges,
  with 1–64 cuts and slide. It preserves seams, authored normals, and materials,
  selects the new chords, and shares native previews with Python/CLI/MCP.
  The separate boundary Connect command inserts one planar repair quad.
- Dissolve removes selected interior edges or vertices while rebuilding their
  planar surface regions. Native previews and explicit agent commands retain
  compatible corner attributes and reject ambiguous edits atomically. See
  [Dissolve](docs/MODELING_DISSOLVE.md).
- Detach moves or copies source faces into a new object with compatible shape
  animation and editing data. Attach merges explicit objects into a target,
  with world placement and materials retained, plus an explicit evaluated-bake
  option for independently animated/deformed sources. See
  [Detach and attach](docs/MODELING_OBJECT_COMBINE.md).
- Freeze transforms clears object TRS through an editable final XForm while
  preserving the evaluated shape and earlier stack. Reset transforms returns
  the object to its identity pose. Both use explicit animation controls. See
  [Freeze, reset, and XForm](docs/TRANSFORM_FREEZE_RESET.md).
- Typed property tracks animate supported modifier values and shared PBR
  factors. Native property controls, timeline editing, Python handles, and
  CLI/MCP use the same commands; integer and boolean fields use Step keys.
  See [Property animation](docs/PROPERTY_ANIMATION.md).
- Simple Deform provides editable Bend, Twist, and Taper in an explicit local
  axis frame, with angle/factor animation and transformed authored normals.
  Native settings and sync/async Python share the same modifier commands.
  See [Simple Deform](docs/SIMPLE_DEFORM.md).
- UV0 transforms edit all mapped faces or an explicit face subset with
  translation, counterclockwise rotation, signed scale, and pivot. Native
  staged controls include a source/candidate 2D layout preview, island tools,
  grid packing, conformal flattening of complete mapped disk charts, and
  independent face-local corner editing by pointer or numeric
  coordinates. Python and agents use the same guarded commands. See
  [Textures and UV0](docs/TEXTURES_UV_FULL.md).
- Multiple loop cuts add 1–64 evenly spaced rings with a shared slide control,
  signed local-distance offsets, complete source-to-result topology chains,
  native previews, and agent access. Existing quad loops and boundary-ended
  chains can slide along their rails, including neighboring selected loops.
- Extrude offers regions, individual faces, and an explicit local direction.
  Inset supports distance or percentage, per face or across coplanar convex
  regions, through native previews and the same deterministic agent commands.
- Viewport transform handles support increment snapping for Move, Rotate, and
  Scale, plus visible source-vertex/edge and absolute grid targets for constrained
  Move gestures. Snap modes and values persist in device preferences. Source
  snapping uses the captured gizmo pivot and preserves axis/plane constraints.
  Typed numeric values remain exact. See
  [Snapping](docs/TRANSFORM_SNAPPING.md) and [Vertex snapping](docs/VERTEX_SNAPPING.md).
- glTF/GLB export preserves compatible shape targets and LINEAR/STEP weight
  animation, alongside object motion; unsupported cases report a bake fallback.
- Studio, Three-Point, Product, and Overcast light presets give the native
  Render panel and agents the same deterministic starting arrangements.
  Preview, Apply, Reset, Save, and undo preserve camera/output settings.
  See [Rendering](docs/RENDERING.md).
- Three executable modeling acceptance fixtures cover a beveled recessed prop,
  hard-surface handle, and simple chair. Frozen command arrays run through
  native smoke, CLI, Python, MCP, save/reopen, and journal replay; 12 CPU render
  comparisons are pixel-identical. Native OS input remains an open gate.
  Find shortcuts in the [action search](docs/ACTION_SEARCH.html). Try the [four-tool cube](docs/MODELING_BASICS.md), then the [modeling workflows](docs/MODELING_WORKFLOWS.md).
- Rounded outer-edge bevel also works after adding an inset and recess. The
  regression preserves cavity geometry and UVs, with strict source/final
  validation and a 64-case width/segment sweep. Use explicit convex outer
  edges; all-edge bevel still rejects concave cavity edges. See
  [Bevel after recess](docs/MODELING_BEVEL_AFTER_RECESS.md).
- The [generated registry reference](docs/REGISTRY_REFERENCE.md) lists every source scene command and native editor action. Use `ezee compatibility --json` to inspect the supported project schemas. Discover the registry of the
  binary in use through `ezee.exe registry --json`, JSON-RPC
  `registry.discover`, Python `Client.registry()`, or MCP `ezee_registry`.
- python/ezee: dependency-free synchronous and asynchronous Python clients for a headless Rust service or the live editor. Async jobs provide awaitable progress, cancellation, and explicit reconnect/session replacement.
- python/ezee/mcp.py: MCP tools backed by the same shared command engine and either document mode, with opt-in inline rendered images for visual review.
- Compact scene summaries and wireframe snapshots expose world-space bounds,
  counts, frame-aware evaluated geometry, and explicit truncation through
  CLI, Python, MCP, and the native bridge. See
  [Agent snapshots](docs/AGENT_SNAPSHOTS.md).
- The supported CPU renderer: deterministic triangle BVH, scalar PBR, textures,
  point lights, environment, frame-aware animation evaluation, and atomic PNG
  or scene-linear RGB float32 EXR still/range output through CLI/Python/MCP.
  EXR retains unclipped radiance, sRGB/Rec.709 primaries and D65 white; PNG and
  the preview use the display transform. A circular thin lens adds
  depth of field to CPU Rendered preview and image output; GPU Solid/Material
  preview remains pinhole. Native still-render buttons use a worker with row
  progress and cancellation; stale or cancelled results cannot replace output.
- Agents can also start non-blocking still or frame-range renders, inspect UUID
  job progress and reproducibility metadata, and request cancellation through
  JSON-RPC, Python, MCP, or the live native bridge. Long-lived JSON-RPC and
  bridge clients can opt into `render.job.progress` notifications; polling
  remains available everywhere.

## Build and run

Requires Rust 1.88.0. On Windows:

```powershell
cargo test --workspace
cargo build --workspace
cargo run -p ezee-app
```

Portable Windows builds need no Rust installation. Extract the entire ZIP and
run `START_EZEE.cmd`; `TEST_THIS_BUILD.md` lists the modeling, animation,
rendering, and agent checks. See [Component selection](docs/MODELING_SELECTION.md)
for box/lasso selection and the current loop/ring behavior. In component mode,
choose **Lasso select** or press **Shift+B** and drag around the components.
Shift adds to the selection, Ctrl subtracts, and Escape cancels.

`START_GLB_EXR_EXPORT_DEMO.cmd` opens the saved blue bevel/HDR gold scene.
Use **Render EXR** for compositing or **Render PNG** for a display image after
saving a working copy. The sample includes its GLB, EXR, PNG, journal and two
numbered EXR frames. `START_VERTEX_SNAPPING_DEMO.cmd` opens the Move snapping
fixture; enable **Vertex snap**, then drag a shaft or plane handle toward a
visible source vertex. These launchers describe source functionality; the
dated package verification in [Progress](docs/PROGRESS.md) identifies tested builds.

The [candidate support policy](docs/SUPPORT_POLICY.md) records the tested host,
file/API compatibility, manual updates/rollback, and useful issue reports.
[Accessibility status](docs/ACCESSIBILITY.md) and [performance measurements](docs/PERFORMANCE.md)
state the current evidence and remaining alpha gates.

The portable build includes `START_MODELING_WORKFLOWS_DEMO.cmd` for the prop,
`START_MODELING_HANDLE_DEMO.cmd`, and `START_MODELING_CHAIR_DEMO.cmd`. Open
their matching `samples/modeling-*-base.ezee` or `-source.ezee` files to follow
the [numeric exercises](docs/MODELING_WORKFLOWS.md); final scenes, journals,
and deterministic CPU reference PNGs are included beside them.

`START_BEVEL_AFTER_RECESS_DEMO.cmd` opens the reverse-order bevel regression.
Its matching recessed source is `samples/bevel-after-recess-source.ezee`.

Run `START_KNIFE_DEMO.cmd` to cut the two-face source with viewport endpoints
or explicit source IDs. Preview, Apply/Enter, Cancel/Escape, Save, and undo
share one command path. Cuts must run between source-boundary points on convex
planar faces; interior endpoints, crossing cuts, concave faces, and projected
cut-through remain planned. See [Knife / Cut](docs/MODELING_KNIFE.md).

Run `START_KEY_TIME_SCALE_DEMO.cmd`, select keys in **KEYFRAME EDITOR**, and
choose **Retime selected keys... > Scale around pivot**. Edit **Pivot frame**
and **Time scale**, then Preview/Apply or Cancel. Negative scales reverse key
order; unselected destination collisions reject atomically. See
[Keyframe editing](docs/ANIMATION_KEYFRAMES.md).

Run `START_DEPTH_OF_FIELD_DEMO.cmd` and expand **Render > Camera > Depth of
field**. Adjust **Aperture radius** and **Focus distance**, then use CPU
**Rendered preview** or **Render PNG**. Radius is in scene units and focus is
distance along the camera's forward axis; radius zero restores pinhole.
GPU Solid/Material preview stays sharp. The bundled focused and pinhole PNGs
use the same camera pose. See [Rendering](docs/RENDERING.md).

In Face mode, open **Extrude…** or **Inset…** to try individual faces, region
inset, percentage inset, or a local extrusion direction. The existing Preview,
Apply, Cancel, Save, and undo behavior covers every option. See
[Extrude and inset](docs/MODELING_EXTRUDE_INSET.md) for the supported geometry.

Click **+ Create** or find **Create primitive** with F3 for cube, plane,
cylinder, and UV sphere dimensions/segment controls. Creation uses the same
undoable commands as Python and agents. See [Primitives](docs/MODELING_PRIMITIVES.md).

For multiple loop cuts, select one seed edge, open **Loop cut…** (`Ctrl+R`),
and set **Cuts** to 2–64. **Slide** offsets the evenly spaced group. Preview,
Apply, Save, Cancel, and undo use the shared command path. Portable builds
include **START_LOOP_DEMO.cmd**; see [Loop cuts](docs/MODELING_LOOP_CUT.md).
Enable **Distance offset** to enter signed object-local meters instead.
After Apply, keep the resulting edges selected and choose **Slide selected edges…**
from Properties or F3 to move existing loops without changing their IDs.
See [Edge slide](docs/MODELING_EDGE_SLIDE.md) for rail and boundary rules.

For boundary repair, choose **Fill holes…** in Edge mode (`Ctrl+Shift+F`) or
**Triangulate faces…** in Face mode (`Ctrl+T`). Both offer preview and undo.
Run `python examples/topology_model.py --binary target/release/ezee.exe` or
use **START_TOPOLOGY_DEMO.cmd** in a portable build. See
[Topology editing](docs/MODELING_TOPOLOGY.md) for boundaries and attribute rules.

For a saved modifier example, run `python examples/modifier_model.py` and open
`artifacts/modifier-model.ezee` in the native UI. See
[Bevel contract](docs/MODELING_BEVEL.md) for the current scope.

For bridge editing, portable builds include `START_BRIDGE_DEMO.cmd`, which
opens two cap polygons with their boundary edges selected. Switch to Edge
mode and use **Bridge edge loops...** in Properties or F3. Run
`python examples/bridge_model.py --binary target/release/ezee.exe` to recreate
the source, finished project, and render. See [Bridge contract](docs/MODELING_BRIDGE.md).

In a build from the latest workspace source, select two or more edges in Edge
mode and choose **Connect selected edges...** to set Segments and Slide. Only
the selected edges receive cuts. Run `python examples/interior_connect_model.py`
against the rebuilt CLI for an editable ring example with replay and a PNG.
See [Connect](docs/MODELING_CONNECT.md) for supported selections and endpoint
triangulation.

For source-component editing, run `python examples/component_transform_model.py`.
It saves/reopens a tapered-box example and renders a deterministic PNG. See
[Component transforms](docs/MODELING_TRANSFORMS.md) for Local/World axes,
pivots, previews, and shape-key behavior. Portable builds include the project
and a `START_COMPONENT_DEMO.cmd` launcher.

For deformation authoring, portable builds include `START_SHAPE_DEMO.cmd`.
Use Properties > SHAPE KEYS > Edit target to transform source components in
an isolated target, then finish editing and key the weight. The same operation
is available as Python `Client.transform_shape_key()` and
`ObjectHandle.transform_shape_key()`. See [Human quick start](docs/HUMAN_QUICKSTART.md).

Run `START_SIMPLE_DEFORM_DEMO.cmd` for animated Bend, Twist, and Taper bars.
Scrub frames 0–24, then edit the selected modifier in Properties or key its
angle/factor under Property Animation. Add segments before the deformer for
smooth curves; it retains the source cage and does not add tessellation.

For texturing, run `START_UV_TRANSFORM_DEMO.cmd` and expand **UV Layout**
in Properties. Adjust U/V offset, angle, scale, or pivot; inspect the layout,
then Apply or Save. Reset discards the draft. In Face mode, enable **Selected
faces only** before editing to keep other mapped faces unchanged.
The same panel includes **Grid pack**, bounded **Mark seams**/**Clear seams**,
and connected-island projection through **Unwrap islands**. See
[UV layout](docs/TEXTURES_UV_FULL.md) for scope and limits.
In a build from the latest workspace source, choose **Corners** to move
individual face-local UV handles. The handle list and Active U/V or Selected
delta U/V fields support precise keyboard/numeric edits. Apply or Save commits
the staged `mesh.uv_set` changes; Reset discards them without welding seams.

Run `START_LIGHT_PRESETS_DEMO.cmd` for the PBR lighting sample. Expand
**Render**, choose a light preset, then Apply render settings or Reset.
Save includes the preview atomically. The sample includes four rendered
comparisons; `examples/light_presets_model.py` recreates them through Python.

![Isolated shape-target editor](docs/images/shape-target-editor.png)

For connected-edge and adjacent-vertex bevels, run
`python examples/selected_bevel_model.py --overwrite`; it writes a project and
deterministic PNG to `artifacts/`.

For non-destructive edge/vertex masks, run
`python examples/modifier_masks_model.py --overwrite`; it saves/reopens the
source cages and modifier masks before rendering both examples. Native projects
now save schema 22 and migrate schemas 1–21 in memory. Schema 14 added
persistent named vertex/edge/face selections; schema 15 embeds imported glTF
base-color images so projects and journals remain portable. Schema 16 stores
Bevel miter and overlap-clamp options. Schema 17 adds optional custom profile curves,
schema 18 adds explicit open-surface Bevel modes, schema 19 adds XForm, and
schema 20 adds modifier/material property tracks, and schema 21 adds Simple Deform.
Schema 22 adds camera aperture radius and axial focus distance. Older cameras
default to pinhole radius `0` and focus distance `10`; opening leaves the
original file unchanged until an explicit Save. Stale selection sets are
removed atomically when topology edits retire a member source ID.

Bevel offers **Auto**, **Patch**, and **Sharp** miters and an optional
**Clamp overlap** control for supported local width collisions. Existing calls
keep their default geometry; new options commands report the effective width.
Run `python examples/bevel_options_model.py --binary target/release/ezee.exe`
for a saved/replayed comparison. See [Bevel](docs/MODELING_BEVEL.md).

Custom bevel cross-sections use bounded normalized samples through
`profile_curve`; the native graph and numeric point rows share the same
validated data. Run `python examples/bevel_profile_model.py --binary
target/release/ezee.exe` for editable round/asymmetric modifiers and a clamped
custom source edit. See [Profile curves](docs/MODELING_BEVEL.md#custom-profile-curves).

For open surfaces, choose **Boundary corners** in Vertex mode to trim a planar
convex outline, or **Open interior edges** in Edge mode to bevel two-face edges
while preserving existing borders. Both support scalar/custom profiles, local
overlap clamping, native previews, modifiers, and Python helpers. Run
`python examples/bevel_boundary_model.py --binary target/release/ezee.exe`
or **START_BEVEL_BOUNDARY_DEMO.cmd** in a portable build. See
[Open-surface bevel](docs/MODELING_BEVEL_BOUNDARY.md).

For object assembly, select faces and choose **Detach faces** in Face mode,
or select a target and choose **Attach objects** in Object mode. Both offer
preview, Apply/Cancel, undo, and save support. Run
`python examples/object_combine_model.py --binary target/release/ezee.exe`
or **START_OBJECT_COMBINE_DEMO.cmd** in a portable build.

For transform cleanup, use **Freeze transforms** or **Reset transforms** in
Object mode. Freeze appends an XForm after the current stack; Reset changes
the object's placement without compensation. Both preview through the same
Apply/Cancel/Save path. Animated transforms require an explicit current-frame
bake or key-clear choice. Run `examples/transform_freeze_model.py` or
**START_TRANSFORM_FREEZE_DEMO.cmd**. See [Transform cleanup](docs/TRANSFORM_FREEZE_RESET.md).

For a repeated local-space layout, run
`python examples/array_model.py --overwrite`; it saves/reopens a four-copy
Array modifier and renders the evaluated result.

Solidify is available through the native modifier inspector and
`Client.add_solidify`; it closes open source boundaries with a validated shell.

Subdivision is available through the native modifier inspector and
`Client.add_subdivision`; it supports separate viewport/render Catmull-Clark
levels from 0 through 4.

Weighted Normal is available through the native modifier inspector and
`Client.add_weighted_normal`; it stores area-weighted per-face-corner normals
with a strength from 0 to 1 and carries them through CPU/GPU shading and glTF
export while preserving the editable source mesh.

Per-face material slots are available through the native material inspector,
Python, JSON-RPC, and MCP. Add materials to an object's ordered slot list,
then assign explicit source face IDs; faces without a slot use the object's
legacy material fallback. Topology edits propagate source face slots, and
glTF export groups evaluated triangles into one primitive per resolved material.

glTF 2.0 import is available through `ezee import-gltf input.gltf output.ezee`
or the same command with `input.glb`,
Python `app.import_gltf(path)`, and MCP `ezee_import_gltf`. It supports a bounded
subset of meshes, scalar PBR materials, hierarchy transforms, camera, point
lights, and basic transform animation. See [Interchange](docs/INTERCHANGE.md)
for the supported subset and warnings.

Export uses `ezee export-gltf source.ezee output.glb` or
`app.export_gltf("output.glb")`; `.gltf` keeps the JSON representation.
GLB stores supported geometry, animation and PNG image buffer views directly
in its binary chunk. Render linear output with
`ezee render source.ezee beauty.exr`, or use `format="exr"` for SDK frame
ranges. `examples/glb_exr_export_demo.py` creates a small saved scene, portable
GLB, display PNG, linear EXRs and replay report through the shipped SDK.

OBJ/MTL convenience import is available in the native **Import...** panel,
`ezee import-obj input.obj output.ezee`, Python `app.import_obj(path)`, and MCP
`ezee_import_obj`. It preserves polygon loops, UV seams, corner normals,
object/group boundaries, and basic scalar MTL values. The panel also supports
glTF import. See [Interchange](docs/INTERCHANGE.md) for the current limits and
the original sample in `examples/obj/`.

The app requires a wgpu-capable GPU. A deterministic non-interactive capture is
available for CI and visual checks:

```powershell
cargo build --workspace
target/debug/ezee-app.exe --smoke artifacts/native-smoke.png
target/debug/ezee-app.exe --smoke artifacts/native-smoke-modifier.png --smoke-modifiers
target/debug/ezee-app.exe --smoke artifacts/native-smoke-material.png --smoke-materials
target/debug/ezee-app.exe --smoke artifacts/native-smoke-textures.png --smoke-textures
target/debug/ezee-app.exe --smoke artifacts/native-smoke-components.png --smoke-components
target/debug/ezee-app.exe --smoke artifacts/native-smoke-component-transforms.png --smoke-component-transforms
target/debug/ezee-app.exe --smoke artifacts/native-diagnostics.png --smoke-diagnostics
target/debug/ezee-app.exe --smoke artifacts/native-smoke-connected-bevel.png --smoke-bevel
target/debug/ezee-app.exe --smoke artifacts/native-smoke-vertex-bevel.png --smoke-vertex-bevel
target/debug/ezee-app.exe --smoke artifacts/native-smoke-rounded-bevel.png --smoke-rounded-bevel
target/debug/ezee-app.exe --smoke artifacts/native-smoke-modifier-masks.png --smoke-modifier-masks
target/debug/ezee-app.exe --smoke artifacts/native-smoke-mirror.png --smoke-mirror
target/debug/ezee-app.exe --smoke artifacts/native-smoke-array.png --smoke-array
target/debug/ezee-app.exe --smoke artifacts/native-smoke-solidify.png --smoke-solidify
target/debug/ezee-app.exe --smoke artifacts/native-smoke-subdivision.png --smoke-subdivision
target/debug/ezee-app.exe --smoke artifacts/native-smoke-orthographic.png --smoke-orthographic
target/debug/ezee-app.exe --smoke artifacts/native-smoke-auto-key.png --smoke-auto-key
target/debug/ezee-app.exe --smoke artifacts/native-smoke-operation-panel.png --smoke-operation-panel

# Optional native-GPU material parity checks
cargo test -p ezee-app gpu_ --locked -- --ignored --nocapture
```

The modeling Operation panel previews Extrude, Inset, Loop cut, selected Bevel,
and Bevel all-edges through disposable validated transactions. Apply or Save
commits the current preview as one undo step; Escape cancels it. See
[viewport interaction](docs/VIEWPORT_INTERACTION.md) for document and agent rules.

The GPU material preview evaluates all saved point lights (up to 32), using the
CPU renderer's direct GGX/Smith formula. `examples/lighting_model.py` creates a
three-light comparison scene; portable Windows builds include
`START_LIGHTING_DEMO.cmd`. The viewport includes cached BVH hard point-light
shadows on supported GPUs. Environment lighting and reflected paths still
differ from the CPU render. See [Rendering](docs/RENDERING.md) for the exact boundary.

The headless workflow:

```powershell
New-Item -ItemType Directory -Force artifacts | Out-Null
target/debug/ezee.exe new artifacts/model.ezee
target/debug/ezee.exe run artifacts/model.ezee examples/commands.json
target/debug/ezee.exe validate artifacts/model.ezee
target/debug/ezee.exe inspect artifacts/model.ezee
target/debug/ezee.exe render artifacts/model.ezee artifacts/model.png
target/debug/ezee.exe render-range artifacts/model.ezee artifacts/frames --start 0 --end 24
target/debug/ezee.exe registry --json > artifacts/public-registry.json
```

Record and reproduce a modeling session with the versioned command journal. A
journal contains its exact starting snapshot, typed command batches, undo/redo
events, origin/action metadata, revisions, content digests, and allocation-state
digests. Export it with Python `app.save_command_log(path)` or MCP
`ezee_command_log_save`, then reconstruct a new project:

```powershell
target/debug/ezee.exe replay artifacts/session.json artifacts/replayed.ezee
```

CLI replay accepts stdin with `-`, supports `--dry-run`, and refuses to replace
an existing target. See [Command journals](docs/COMMAND_LOG.md) for the Python,
JSON-RPC, and MCP contracts.

The JSON-RPC service reads one request per line:

```powershell
'{"jsonrpc":"2.0","id":1,"method":"protocol.describe"}' |
  target/debug/ezee.exe serve
```

Long-running render jobs can also stream progress. Send
`render.job.subscribe` once, then receive `render.job.progress` JSON-RPC
notifications while the service remains connected; send
`render.job.unsubscribe` to stop them. The Python equivalent is
`app.render_subscribe()` plus `app.poll_events()`. Existing clients may keep
polling `render.job.status`.

Discover the same versioned command registry used by Python and MCP:

```powershell
target/debug/ezee.exe commands
target/debug/ezee.exe commands mesh.extrude --json
python tools/generate_commands.py --check
```

The Python SDK exposes generated typed methods as `app.commands.*`; the
hand-written helpers remain available for concise scripts. Native editor
actions are generated as `app.actions.ui_frame_all()` and related methods;
they require `Client(bridge=...)` and return a typed result with status,
revision, and digest metadata. See the generated
[command reference](docs/COMMAND_REFERENCE.md) and
[registry reference](docs/REGISTRY_REFERENCE.md) for names, contexts, schemas,
result variants, and modeling contracts.

Before integrating an agent, query the compatibility contract:

```powershell
target/debug/ezee.exe compatibility --json
```

The same read-only contract is available as `Client.compatibility()` and the
MCP `ezee_compatibility` tool. Run
`python examples/agent_workflow.py --binary target/debug/ezee.exe` for the
complete modeling, PBR, animation, rendering, journal-replay, and failure-
recovery fixture. See [Agent workflow](docs/AGENT_WORKFLOW.md).

Bundle a native project and its referenced textures for a portable handoff:

```powershell
$env:PYTHONPATH = "python"
python -m ezee.project pack artifacts/model.ezee artifacts/model.ezee-pack
python -m ezee.project unpack artifacts/model.ezee-pack artifacts/model-handoff
```

See [portable project packs](docs/PROJECT_PACKAGING.md) for manifest,
checksum, missing-asset, and overwrite rules.

Inspect topology with **Mesh diagnostics…** in native Properties or F3.
`ezee diagnostics project.ezee [object-id] --json` reports committed cages;
`ezee diagnose-mesh examples/mesh-fixtures/non-manifold-edge.json` preflights
invalid input. Python `app.mesh_diagnostics()` and MCP `ezee_diagnostics` share
the same findings. See [mesh diagnostics](docs/MESH_DIAGNOSTICS.md).

The Python integration tests start the real Rust service:

```powershell
python -m pip install "jsonschema>=4.23,<5" "pytest>=8,<9"
$env:PYTHONPATH = "python"
python -m pytest -q python/tests
```

## Work with an agent in the native editor

Start the editor with an explicit connection descriptor:

```powershell
target/debug/ezee-app.exe --agent-bridge artifacts/ezee-agent.json
```

In another terminal, set `PYTHONPATH` to the checkout's `python` directory
(or install the SDK with `python -m pip install -e ./python`), then connect
Python to that same open document:

```python
from ezee import Client

with Client(bridge="G:/DEV/EZEE_3D/artifacts/ezee-agent.json") as app:
    print(app.inspect())
    cube = app.create_cube("Agent cube")
    app.add_bevel(cube, 0.08, segments=4)
```

`create_cube()` returns an integer-compatible `ObjectHandle`. It stores only
the stable ID and owning client, so `cube.inspect()`, `cube.evaluate()`, and
`cube.add_bevel(...)` always operate on current scene state while existing
integer-based scripts continue to work. `AsyncClient` provides awaitable
`AsyncObjectHandle` values; see [Agent API](docs/AGENT_API.md#python) for the
handle methods and stale-project behavior.

The same workflow is available as `python examples/live_agent_model.py
--bridge G:/DEV/EZEE_3D/artifacts/ezee-agent.json --output
G:/DEV/EZEE_3D/artifacts/live-model.ezee`.

For an MCP host, launch `python -m ezee.mcp --bridge` with that descriptor's
absolute path. Both clients share the native scene, selection, revisions, and
undo/redo history. Apply or reset pending UI drafts before agent writes. The
bridge binds only to loopback, authenticates with the descriptor token, and
removes its descriptor on clean exit. Without `--agent-bridge`, the editor has
no agent listener. Headless clients continue to own separate documents.

See [Agent API](docs/AGENT_API.md#connect-to-the-live-native-editor) for setup,
revision recovery, render snapshots, and native integration testing.

Read [ROADMAP.md](ROADMAP.md) for scope and
[the foundation decision](docs/decisions/0001-foundation.md) for the initial
architecture boundaries.

Read [Human quick start](docs/HUMAN_QUICKSTART.md) for the current controls and
[Agent API](docs/AGENT_API.md) for Python and MCP setup.

Open **Help** in the toolbar or **Getting started and shortcuts…** in the Keymap
menu for a compact workflow
guide and shortcuts reflecting your active profile and overrides. Portable
builds include `START_GETTING_STARTED.cmd`; source builds accept `--guide`.
Read [3ds Max to EZEE](docs/MAX_TO_EZEE.md),
[Blender to EZEE](docs/BLENDER_TO_EZEE.md), or
[Maya to EZEE](docs/MAYA_TO_EZEE.md) for familiar workflow references.
[Alpha readiness](docs/ALPHA_READINESS.md) separates verified development
features from the remaining human-input, accessibility, review, and release gates.

Press `F3` in the native editor to search the shipped actions, or right-click
the viewport to open the same catalog directly under the pointer. Results show
the active profile's shortcut and a short description; both paths run the same
dispatcher as the toolbar and keyboard bindings.
The bottom status bar also reports the active mode/tool, frame, units, operation
message, and current orientation, snapping, and Auto-key state.
It also displays the active Max, Blender, Maya, or EZEE keymap after profile
changes. A first-launch chooser helps a new user pick a familiar profile.
Use **Edit shortcuts** beside the selector to create per-profile overrides;
conflicts are shown before Apply, and overrides live in a separate
`keymap-overrides.json` file.
Modeling actions open a non-modal Operation panel with viewport previews for
Extrude, Inset, Loop cut, and Bevel. Preview uses a disposable validated scene;
Apply or Save commits it as one undoable command, while Escape cancels it.

The compact timeline keyframe editor filters objects and transform/shape-weight/property
tracks. Select a marker or an exact subframe from the key list to retime, edit
values/interpolation, or delete it with one-step undo. Save includes pending key
edits, and live agents wait until human drafts are applied or reset.

Run **START_PROPERTY_ANIMATION_DEMO.cmd** in the portable build, or
`python examples/property_keying_model.py --binary target/release/ezee.exe`.
Scrub frames 0–24 to see an editable Bevel/XForm change alongside shared paint.
In Properties open **Property Animation** to key a supported value explicitly.
The saved scene, source setup, and two endpoint CPU renders are included.

![Modifier and shared-material animation at frames 0 and 24](docs/images/property-animation-render.png)

The complete roadmap remains active. Knife interior intersections and projected
cut-through, persisted seam tables, additional UV sets, curved-surface flattening,
concave/saddle bevel,
additional modifiers, richer animation playback, and full interchange remain
outstanding. The earlier `20261111-quadrangulate-retime-normals` portable build
passed fresh extraction checks; see [current progress](docs/PROGRESS.md) for
the latest package's evidence. Refraction and HDR IBL/reflection parity remain later work.

![Native development build with evaluated Bevel](docs/images/modifiers.png)

![Selected-edge chamfer with new face selected](docs/images/selected-bevel.png)

![Connected-edge corner miter](docs/images/connected-bevel.png)

![Six-segment rounded edge profile](docs/images/rounded-bevel.png)

![Native explicit Bevel mask controls](docs/images/modifier-masks.png)

![Native document edited by Python and MCP through the live bridge](docs/images/live-agent.png)

![CPU render of masked edge and vertex modifiers](docs/images/modifier-masks-render.png)

![Adjacent selected-vertex bevel](docs/images/vertex-bevel.png)

![Rendered connected-edge and vertex bevel example](docs/images/selected-bevel-render.png)

![PBR material inspector](docs/images/material-inspector.png)

![Project-relative texture and UV0 preview](docs/images/textures.png)

![Deterministic headless CPU render](docs/images/render.png)

![Frame-aware native timeline](docs/images/animation.png)

![Compact keyframe editor](docs/images/keyframe-editor.png)

![Deterministic animated frame render](docs/images/animation-render.png)
