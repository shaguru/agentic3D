# Local automation

The executable end-to-end fixture is documented in
[AGENT_WORKFLOW.md](AGENT_WORKFLOW.md). It covers the Python SDK workflow,
structured failure recovery, command-log replay, and the equivalent MCP tool
sequence.

Build with `cargo build --workspace`. The `ezee` executable supports a
line-delimited JSON-RPC 2.0 stdio service. By default the Python SDK starts that
service as a child process; each client owns a separate headless document.
An opt-in bridge lets Python and MCP instead share the document open in the
native editor, including its selection and undo history.

This development API supports cube creation, transforms, face and edge
selection, extrude, convex-face inset, edge discovery, basic quad loop cut,
bounded multi-segment/profile all-edge and selected-edge bevel, connected
 selected-edge, and one-segment selected-vertex bevel, typed Bevel, Mirror, Array, Solidify, and Catmull-Clark Subdivision modifiers, shared PBR material creation/edit/rename/assignment/removal,
vertex/edge/face selection and deletion, project-relative texture/UV assets,
persisted render and animation settings, deterministic headless PNG
rendering, save/open, undo/redo, scene inspection, and deterministic animation
evaluation plus frame-range output. The supported interchange path also exports
the evaluated render scene to a self-contained glTF 2.0 JSON file.
Both document modes use the same commands and revision guards.

Before a workflow or journal handoff, `app.compatibility()` (or the
`ezee_compatibility` MCP tool) returns the exact application, native-project,
command-registry, command-log, and transport versions. The CLI equivalent is
`ezee.exe compatibility --json`. Older native project schemas from 1 through
the reported current version migrate in memory and are written back at the
current schema. Command names and result fields are stable within the reported
registry version; command journals intentionally require an exact application,
schema, registry, revision, digest, and allocation-state match and do not
silently replay across versions.

## Document identity and transactions

Begin with `scene.inspect`. Each new document has a project UUID; reopening a saved `.ezee` preserves it. Object and component IDs are local to that document. A content digest identifies document state, so two fresh cubes can have identical contents and different project IDs. Never use the digest in place of the project ID.

Submit `command.execute` with `project_id`, `expected_revision` and a `commands` array. For example, two `scene.create_cube` entries in one request create two objects in one transaction: one revision, one journal entry, and one Undo. If a later command in the batch fails, earlier commands do not commit. `dry_run` also leaves the document unchanged. Undo and Redo restore content but advance revision themselves; always read the returned revision before another write.

On failure JSON-RPC supplies a readable message and a stable code in `error.data.code`; Python exposes that code as `EzeeError.code`. `project_conflict` means the document is different, `revision_conflict` means the document changed, and `object_not_found` means an ID is no longer valid in this project. Inspect again and rebuild the intended edit from the actual state. Do not retry a stale or timed-out mutation blindly.

## Python

From the repository:

```powershell
$env:PYTHONPATH = "python"
python examples/agent_model.py --binary target/debug/ezee.exe --output artifacts/model.ezee
```

Or install the SDK with `python -m pip install -e ./python`.

```python
from ezee import Client

with Client(binary="G:/DEV/EZEE_3D/target/debug/ezee.exe") as app:
    cube = app.create_cube("Handle", 2.0)
    cap = app.inset(cube, [10], 0.2)
    cap = app.extrude(cube, cap, 0.65)
    print(app.inspect())
    app.save("G:/DEV/EZEE_3D/artifacts/handle.ezee")
```

`create_cube()` returns an `ObjectHandle`: a lightweight integer-compatible
reference to the stable object ID. It does not cache scene data, so
`cube.inspect()`, `cube.edges()`, and `cube.evaluate()` always read the current
document. Common edits can be expressed directly on the handle and remain
ordinary guarded commands:

```python
cube = app.create_cube("Fluent handle")
front = cube.inset([10], 0.2)
cube.extrude(front, 0.4)
bevel = cube.add_bevel(0.08, segments=4)
assert bevel.data()["data"]["id"] == bevel.id
cube.rename("Finished handle")
app.save("G:/DEV/EZEE_3D/artifacts/handle.ezee")
```

The usual client methods remain available and accept handles anywhere an
integer ID was accepted. Use `app.handle(object_id)` to rediscover a handle
after opening a different project or after a topology/session boundary.
`ModifierHandle` provides `data()`, `move()`, `set()`, `apply()`, and
`remove()`. Handles are JSON-serializable integers and never hide a stale
snapshot; a handle from a different open project raises `stale_handle` and
should be rediscovered. Async clients return `AsyncObjectHandle`, whose scene
methods are awaitable.

Face 10 is the built-in cube's +Z face. Use `app.edges(object_id)` to discover
canonical edge endpoint IDs. For imported or edited geometry, query
`app.object(cube)` and choose an ID from its face loops. Topology edits return
`selected_faces` or `selected_edges`, `removed_faces`, `created_faces`, and
`created_vertices`; loop cut also returns `face_remap` and `split_edges`.
Rediscover edges after a cut because crossed edges are retired. Do not assume a
face survives an edit or use array positions as IDs.

Use `app.transform_components(object_id, targets, transform, space="local",
pivot=None)` for source-cage modeling transforms. `targets` accepts one or more
of `vertices`, `edges`, and `faces`; shared endpoints are transformed once and
duplicate targets are rejected. `transform` has `translation`,
`rotation_degrees`, and positive `scale` fields. World space converts through
the object's current-frame animated transform. An omitted pivot uses the mean
of unique selected source vertices; provide a three-component pivot in the
chosen space for a fixed center. Topology, IDs, UV0, and selection are preserved;
shape-key targets receive the same affine edit as the basis. The command is
atomic, undoable, dry-runnable, and available as `mesh.transform_components`
through CLI/JSON-RPC/MCP and the generated command registry. See
[component transforms](MODELING_TRANSFORMS.md).

Use `app.mesh_diagnostics(object_id, target="source")` to inspect the committed
basis cage, or choose `target="viewport"`/`"render"` with an optional frame.
`app.mesh_diagnostics(mesh=raw_mesh)` preflights rejected geometry without adding
it to the document. JSON-RPC `mesh.diagnostics` and MCP `ezee_diagnostics` return
the same versioned findings, affected IDs, suggestions, and separate editable/
renderable validity flags. Reads preserve revision, selection, and the journal.
See [mesh diagnostics](MESH_DIAGNOSTICS.md) for schema and scope details.

For a smaller overview, `app.summary()` returns deterministic world-space
bounds and compact per-object geometry counts; `app.snapshot()` adds bounded
wireframe vertices and edges. Both accept `target="source"`, `"viewport"`, or
`"render"`, optional `frame`, object filters, and explicit output budgets. MCP
exposes `ezee_summary` and `ezee_snapshot`, with the same typed output contracts.
See [compact agent snapshots](AGENT_SNAPSHOTS.md) for the full review workflow.

Loop cut is the `mesh.loop_cut` command. Its `edge` is `{ "from": id, "to": id }`
and `position` is in `(0, 1)`, measured from the lower seed endpoint ID and
propagated through a connected quad strip or closed ring.

For multiple cuts, `app.loop_cut_offset(object_id, edge, count=2, offset=0.0)`
uses a signed absolute offset in object-local meters from the centered cuts.
Positive values move toward the seed's higher endpoint ID; the offset is divided
by each crossed source-edge length, and every resulting fraction must remain
inside `(0, 1)`. The offset command is additive (`mesh.loop_cut_offset`) and
keeps the existing `mesh.loop_cut_multiple` slide contract unchanged. Zero
offset produces the same topology and IDs as centered multiple cuts. It is
available through generated Python commands, object handles, async handles,
JSON-RPC, CLI, and MCP with the same dry-run, revision, save, replay, and
atomic rollback rules.

Existing edge loops can be moved without changing topology with
`app.slide_edges(object_id, edges, factor)` or
`cube.slide_edges(edges, factor)`. The signed factor is finite and in
`[-0.99, 0.99]`; it interpolates each selected vertex toward a deterministic
adjacent quad rail. Targets must be complete regular quad loops or open chains
ending at mesh boundaries, with two unselected rails per selected vertex.
Input ordering and endpoint direction do not alter orientation. IDs, topology,
UV corners, materials, selection, and sparse shape-key semantics are preserved;
the command returns `{object_id, vertex_ids, face_ids, pivot}` and is atomic,
undoable, dry-runnable, revision guarded, and replayable. See
[existing edge slide](MODELING_EDGE_SLIDE.md).

Named source selections are useful when a workflow revisits the same region:

```python
app.select_faces(cube, [10])
app.save_selection_set("front-cap")
app.clear_selection()
app.apply_selection_set("front-cap")
sets = app.selection_sets()
```

`selection.save_set`, `selection.apply_set`, and `selection.delete_set` are
versioned commands. `selection.sets` and MCP `ezee_selection_sets` provide the
same read contract. A set contains one object and one component kind; if a
topology edit retires any stored source ID, the whole set is removed so a
subsequent apply cannot silently target a partial region. Sets persist through
save/reopen and participate in undo/redo.

### Multi-object selection and UV packing

Object-mode selection and deterministic UV layout use the same typed command
registry as every other agent edit. Select explicit IDs with
`app.commands.scene_select_objects(object_ids=[left, right], operation="replace",
active_object=right)`. `operation` is `replace`, `add`, or `subtract`; IDs are
sorted and duplicate or stale IDs reject atomically. The active object is kept
as a separate focus, and subtracting the last object clears component
selection. The command is undoable and persists through save/reopen and journal
replay. The MCP equivalent is an `ezee_execute` command named
`scene.select_objects`; the CLI accepts the same object in `ezee run` input.

Pack existing source UV0 rectangles with
`app.commands.mesh_uv_pack_grid(object_id=cube, face_ids=[10, 9],
padding=0.1)`. Face IDs are optional (empty means every mapped face), input
order does not affect the row-major grid, and `padding` is in `[0, 0.5)`.
Unmapped, duplicate, or invalid faces reject without changing UVs, topology,
history, or the saved project. Aspect ratios and UV seams remain independent.
The generated Python method, CLI `run`, MCP `ezee_execute`, dry runs, undo/redo,
save/reopen, and command-log replay all use this same wire contract. Discover
the exact schemas with `app.command_registry("scene.select_objects",
include_schemas=True)` and `app.command_registry("mesh.uv_pack_grid",
include_schemas=True)` or the corresponding `ezee commands <name> --json` and
`ezee_commands` MCP tool.

### Async Python client

`AsyncClient` is an optional standard-library-only facade over the same typed
JSON-RPC service. It keeps an asyncio event loop responsive by running the
existing synchronous transport in worker threads; it does not create a second
command engine or change ordering, revision guards, or validation.

```python
import asyncio
from ezee import AsyncClient, ReconnectPolicy

async def main():
    async with AsyncClient(
        binary="G:/DEV/EZEE_3D/target/debug/ezee.exe",
        reconnect_policy=ReconnectPolicy(attempts=3, delay=0.1),
    ) as app:
        cube = (await app.commands.scene_create_cube(
            name="Async prop", size=2.0
        ))["id"]
        job = await app.render_start("G:/tmp/async-preview.png", overwrite=True)
        result = await job.wait(timeout=120.0)
        assert result["state"] == "completed"

asyncio.run(main())
```

All ordinary synchronous helpers are available as awaitable methods, including
`create_cube`, `object`, modifiers, materials, animation, `save`, `batch`, and
`command`. `app.commands.*` exposes the generated typed command names. Still and
frame-range rendering returns an `AsyncRenderJob` with `status()`, `wait()`,
`cancel()`, and an optional `events()` iterator. Enable push events with
`await app.render_subscribe()` before consuming `job.events()`.

Transport failures are never retried implicitly: a timed-out write may already
have committed. After deciding whether to reopen the last saved project, call
`await app.reconnect(project=...)` or `await app.replace_session(...)`. A
replacement has fresh revision/history state, so agents must inspect again and
rediscover IDs. `close()` is terminal for that facade until an explicit
`reconnect()` or `replace_session()` call.

## Connect to the live native editor

Launch the editor with a descriptor path chosen for this session:

```powershell
target/debug/ezee-app.exe --agent-bridge artifacts/ezee-agent.json
```

Add `--project artifacts/model.ezee` to open an existing project at startup.
The bridge binds `127.0.0.1` on a random port and writes its authenticated
descriptor atomically. Pass that file's absolute path to clients; there is no
automatic editor discovery or implicit attachment.

```python
from ezee import Client

with Client(bridge="G:/DEV/EZEE_3D/artifacts/ezee-agent.json") as app:
    state = app.inspect()
    print(state["editor"])
    cube = app.create_cube("Live agent cube", 2.0)
    app.add_bevel(cube, 0.08, segments=4)
    print(app.evaluate(cube)["stats"])
    app.save("G:/DEV/EZEE_3D/artifacts/live-model.ezee")
```

For a small reproducible example, run
`python examples/live_agent_model.py --bridge <descriptor.json> --output
<saved-project.ezee>`; it creates a cube and a four-segment Bevel in the live
document and prints the resulting digest.

These edits appear in the running viewport. Undo/Redo in either the UI, Python,
or MCP uses one history. Closing an attached Python client disconnects it;
the native editor stays open. `bridge=` cannot be combined with `binary=` or
`project=`. Without `bridge=`, `Client` still starts its own headless service.

`scene.inspect` and `protocol.describe` include an `editor` object:

| Field | Meaning |
|---|---|
| `shared_document` | This client is connected to the native document. |
| `dirty` | The editor has unsaved content or pending drafts. |
| `pending_drafts` | A transform, modifier, material, render, or animation draft is unapplied. |
| `pending_document_action` | A native document guard dialog is unresolved. |
| `project_path` | The scene's saved path, or null for an unsaved document. |
| `active_render_jobs` | Number of agent render snapshots currently running. |
| `render_uses_snapshot` | Renders use committed state captured when the request is dispatched. |

Writes still require the project UUID and current revision. Another client or
the human can change either between requests; on `revision_conflict`, inspect
again, rediscover affected IDs, and reconsider the edit before resubmitting.
Do not blindly replay a mutation after a timeout: it may already have committed.
The synchronous client closes that connection on timeout; reconnect and inspect.

Additional live-editor errors:

| Code | Recovery |
|---|---|
| `ui_busy` | Ask the human to Apply/Reset drafts and resolve document dialogs. Reads and dry runs remain available. |
| `document_dirty` | Save the current document before `project.open`; an agent cannot discard native unsaved work implicitly. |
| `editor_busy` | Wait for the request queue or either of the two render jobs to finish, then inspect before retrying. |
| `authentication_failed` | Use the descriptor from this editor session. A restart creates a new token and port. |
| `service_closed` | The editor closed or the transport ended; inspect after reconnecting to a live session. |

Save updates the native project path and saved-content baseline. Agent Open
replaces the native document only after drafts/dialogs are clear and the current
document is saved. All file paths refer to the editor machine; use absolute
paths for reproducible save/render/asset operations.

Still and range renders run on worker threads against a committed scene
snapshot. UI edits can continue during rendering; unapplied previews are excluded.
Render results include the snapshot's `project_id` and `revision`, which may
precede the latest editor state. Inspect again before the next write. For long
renders, use `render.job.start` with the same still or range parameters. It
returns the queued status captured before the worker launches: zero progress and a job ID. Polling can already show a later state. In the current source, the first status, later polls,
and progress events all include the effective `camera`, `samples` per pixel,
`width`, and `total_rows` (image height), including overrides supplied for the
job. Older binaries may omit the camera, samples and width. Poll `render.job.status` for `state`, `progress`,
`completed_rows`, `completed_frames`, `result`, or `error`, and use
`render.job.cancel` to request cancellation. The job result uses the same PNG
and reproducibility metadata as synchronous rendering. Jobs retain a bounded
history and never mutate the live scene snapshot.

Python exposes this as `app.render_start(...)`, `app.render_range_start(...)`,
`app.render_job(job_id)`, `app.cancel_render(job_id)`, and
`app.wait_render(job_id, timeout=...)`. MCP exposes `ezee_render_start`,
`ezee_render_range_start`, `ezee_render_job`, and `ezee_render_cancel`.
Long-lived JSON-RPC transports can opt into push notifications with
`render.job.subscribe` and stop them with `render.job.unsubscribe`. Each
notification has no request ID and uses this shape:

```json
{"jsonrpc":"2.0","method":"render.job.progress","params":{"status":{"job_id":"...","state":"running","progress":0.42}}}
```

The full `status` object includes row/frame counters, snapshot project and
revision, final metadata, or a structured error. Notifications are coalesced
to state changes and roughly one-percent progress steps; status polling remains
the authoritative fallback. The Python SDK exposes `app.render_subscribe()`,
`app.render_unsubscribe()`, and non-blocking `app.poll_events()`. The native
bridge routes subscribed events only to the requesting authenticated client.
The MCP adapter continues to use its ordinary tool responses and polling
contract because MCP hosts differ in how they accept server notifications.

The descriptor contains a session token and should stay in a private local
directory, outside version control. It is removed on clean exit. After a crash,
use a new descriptor path or remove the stale file after confirming its editor
has exited; startup refuses to overwrite an existing descriptor. The toolbar
shows connected-client count. Current limits are eight transport connections,
16 queued calls, and 8 MiB per request. This is a local trusted-agent interface,
not a remote or sandboxed scripting service.

## Native integration verification

The optional test launches the real GPU editor, connects two Python clients and
an MCP process, verifies shared state/history and stale-write protection, renders
a snapshot, saves/reopens, captures the viewport, and checks descriptor cleanup:

```powershell
cargo build --workspace --locked
$env:PYTHONPATH = "python"
$env:EZEE_NATIVE_TESTS = "1"
$env:EZEE_NATIVE_CAPTURE_DIR = "G:/DEV/EZEE_3D/artifacts/live-bridge"
python -m unittest python.tests.test_live_editor -v
```

`EZEE_NATIVE_CAPTURE_DIR` is optional; without it, output lives in the test's
temporary directory. This test uses `--smoke <png> --smoke-agent-bridge` with
`--agent-bridge <descriptor.json>` and exits after an agent-driven save. Ordinary
interactive sessions need only `--agent-bridge`.

## MCP launch configuration

The MCP adapter is dependency-free Python and uses stdout only for MCP messages.
Launch it in an MCP host with the following command, arguments, and environment:

```json
{
  "command": "C:/Users/Tom/AppData/Local/Programs/Python/Python310/python.exe",
  "args": [
    "-m", "ezee.mcp",
    "--binary", "G:/DEV/EZEE_3D/target/debug/ezee.exe"
  ],
  "env": { "PYTHONPATH": "G:/DEV/EZEE_3D/python" }
}
```

Use the Python path for the machine running the host. Add `--project` and an
absolute `.ezee` file path to start from an existing project. This documentation
does not register or change the user's agent-host configuration automatically.

For an already-running native editor, replace the headless arguments with:

```json
{
  "command": "C:/Users/Tom/AppData/Local/Programs/Python/Python310/python.exe",
  "args": [
    "-m", "ezee.mcp",
    "--bridge", "G:/DEV/EZEE_3D/artifacts/ezee-agent.json"
  ],
  "env": { "PYTHONPATH": "G:/DEV/EZEE_3D/python" }
}
```

Start the editor first; the adapter reads the descriptor at startup. Do not
combine `--bridge` with `--binary` or `--project`. MCP initialization describes
whether it owns a headless document or shares the native editor.

Tools: `ezee_compatibility`, `ezee_inspect`, `ezee_object`, `ezee_edges`, `ezee_diagnostics`, `ezee_material`, `ezee_assets`, `ezee_evaluate`,
`ezee_render`, `ezee_render_range`, `ezee_render_start`, `ezee_render_range_start`,
`ezee_render_job`, `ezee_render_cancel`, `ezee_execute`, `ezee_undo`, `ezee_redo`,
`ezee_save`, `ezee_open`, `ezee_commands`, `ezee_command_log`,
`ezee_registry`, `ezee_command_log_save`, `ezee_command_log_replay`, and
`ezee_export_gltf`.
`ezee_execute` exposes the Rust-
generated JSON Schema for all supported commands. `ezee_commands` returns the
versioned registry: compact discovery lists stable names, contexts, permissions,
result variants, and documentation paths; pass a command `name` or
`include_schemas: true` to receive complete input, command-envelope, and output
schemas. Use discovery instead of guessing commands. The same registry is
available as `app.command_registry()` and as the generated `app.commands.*`
typed Python surface. The CLI prints it with `ezee commands`, or emits JSON with
`ezee commands mesh.extrude --json`.

Read and artifact tools also publish `outputSchema` in `tools/list`. The
schemas for inspection, selection sets, objects, edges, materials, evaluation,
assets, render metadata, frame ranges, glTF/OBJ reports, and command-log
operations are generated from Rust protocol types. Validate MCP
`structuredContent` against the advertised schema before passing a result to a
later modeling step; this catches protocol drift without relying on prose.

For visual feedback, call `ezee_render` with `include_image: true` to receive the
saved PNG as an inline MCP image alongside the same metadata. Images over 8 MiB
are omitted with an explanation while the successful artifact/metadata remain
available. Use a small review render, such as 512 by 512. See
[MCP_VISUAL_REVIEW.md](MCP_VISUAL_REVIEW.md) for the call and response contract.

For one inventory that includes both scene commands and native editor actions,
use the public registry:

```powershell
target/debug/ezee.exe registry --json
target/debug/ezee.exe registry ui.loop_cut --json
```

The JSON-RPC method is `registry.discover`. Python exposes
`app.registry(include_schemas=True)`, and MCP exposes the read-only
`ezee_registry` tool. Each entry has a stable `kind`: `scene_command` entries
execute through `command.execute` and carry complete schemas when requested;
`native_action` entries describe focused-editor actions such as view changes,
component-mode changes, and modeling-tool activation. The combined registry
currently contains 108 scene commands and 57 native actions (165 entries). See the generated
[REGISTRY_REFERENCE.md](REGISTRY_REFERENCE.md) for the complete catalog.

Native actions execute through the authenticated live-editor bridge only. Read
`app.inspect()` first, then call the generated
`app.actions.ui_frame_all()` wrapper (or the lower-level
`app.native_action("ui.frame_all")` method); the Python client supplies the
current `project_id` and `revision` guard automatically. The result includes
the action name, result label, status text, digest, and whether the scene revision changed. A pending
native draft or document dialog rejects the action with `ui_busy`, and a
headless client reports `bridge_required`. The equivalent JSON-RPC request is:

```json
{"jsonrpc":"2.0","id":1,"method":"native.action","params":
 {"name":"ui.view_front","project_id":"...","expected_revision":7}}
```

MCP exposes the same operation as `ezee_action`; start the adapter with
`python -m ezee.mcp --bridge path/to/agent-bridge.json`.

The registry format is versioned independently from the native project schema.
Every command is version 1 in this development slice, requires the current
project UUID/revision for writes, is one undoable transaction, and supports
`dry_run` through `command.execute` unless its descriptor says otherwise. The
generated reference is [COMMAND_REFERENCE.md](COMMAND_REFERENCE.md); regenerate
and verify it with `python tools/generate_commands.py --check` after building.

1. Inspect to get the project UUID and current revision.
2. Query the target object to resolve component IDs.
3. Send a command batch with that project UUID and expected revision.
4. Check structured results, selection, topology counts, and digest.
5. Save to an explicit path before closing the service.

Each `command.execute` result also carries a deterministic `transaction_id`,
deduplicated `changed_ids`, and a `warnings` array reserved for non-fatal
notices. Dry runs return the same structured fields while leaving the live
revision and digest unchanged.

Writes reject stale revisions. Failed batches do not partially commit. Basic
quad loop cut, the first Bevel modifier, the supported deterministic CPU
renderer, and animation commands are available in both document modes.
`dry_run: true` validates the batch and returns predicted IDs without reserving
them; its digest and revision describe the unchanged live document. Undo/redo
increments the revision and preserves allocation watermarks. Save keeps an
existing target as `.bak` before replacing it. Distances are meters and object
rotations are intrinsic XYZ degrees.

`app.set_render_settings(values)` commits the persisted camera, point lights,
environment, dimensions, samples, bounce limit, and seed. `app.render(path)`
calls the deterministic CPU renderer and returns PNG metadata; pass
`overwrite=True` to replace an existing output intentionally and `frame=` to
render an animated frame. `app.render_range(output_dir, start=..., end=...,
step=...)` writes numbered PNGs and returns frame metadata. MCP discovery
exposes the still and range operations as `ezee_render` and
`ezee_render_range`. See [Deterministic CPU rendering](RENDERING.md).

Camera depth of field uses `settings.camera.aperture_radius` and
`settings.camera.focus_distance`. Read the complete settings before changing
the lens so the camera pose, lights, and output configuration are retained:

```python
settings = app.inspect()["render_settings"]
settings["camera"]["aperture_radius"] = 0.08
settings["camera"]["focus_distance"] = 6.0
app.set_render_settings(settings)
report = app.render("./focused.png")
```

Radius is in scene units; zero retains the existing pinhole pixels. Focus is
axial distance to a plane perpendicular to camera forward, independent of the
look-at target. Omitted legacy fields default to radius `0` and distance `10`.
The deterministic CPU still/range/job paths and native **Rendered preview**
trace the lens; GPU Solid/Material preview stays pinhole. Frame metadata reports
the actual complete `camera`, including overridden lens fields. Lighting presets
preserve them. See [Thin-lens depth of field](RENDERING.md#thin-lens-depth-of-field)
and `examples/depth_of_field_model.py` for bounds and a saved comparison.

`app.export_gltf(path)` and the JSON-RPC `project.export_gltf` method write a
self-contained `.gltf` file or binary `.glb` container. The exporter uses
the current frame's render-target geometry, object transforms, scalar PBR
factors, optional UV0, the saved perspective camera, point lights through
`KHR_lights_punctual`, transform animation, and compatible morph targets/weight
tracks. Modifiers are baked into the evaluated basis and targets. Named shape
targets retain `POSITION`/`NORMAL` deltas and current-frame default weights;
uniformly Linear or Step weight tracks use one glTF `weights` channel sampled at
the union of key times. Overlapping legacy override target lists and non-affine render
modifiers fall back to current-frame geometry. Mixed Linear/Step weight segments
retain targets/current weights and omit weight animation. The returned `warnings`
list records these limits, interpolated-normal shading differences, and any
texture-factor fallback; transform tracks remain available on shape fallback.
See [Interchange](INTERCHANGE.md#gltf-export) for the precise modifier subset. MCP exposes
the same operation as `ezee_export_gltf`. The native `.ezee` project remains the
lossless editable format; glTF base-color texture export embeds supported
project-relative PNG/JPEG files and managed images. Supported base-color
image imports are stored inside current native projects and replay journals.

Imported additive targets preserve overlapping POSITION contributions and
finite signed weights, including values above one. They export POSITION-only
targets; compatible exported animation retains their authored default weights.
JSON glTF and GLB import share the same command/API and native Import panel.
`ShapeKey` adds optional `blend_mode` and `default_weight`, both omitted at
legacy defaults. Query the current registry before constructing targets through
`animation.set_shape_key`. See [morph import](GLTF_MORPH_IMPORT.md) for supported
accessors, animation, precision and resource limits. Native Export adds a human
panel over the existing export API; it introduces no new scene command.

`app.import_gltf(path)` imports the supported subset into the current document
as one undoable transaction. JSON-RPC `project.import_gltf` requires `path`,
`project_id`, and `expected_revision`; Python and MCP `ezee_import_gltf` supply
their current project and revision. The result contains `project_id`,
`revision`, `digest`, and `report` with imported object IDs, counts, and warnings.
The journal embeds resolved `scene.import_data` payloads for replay without the
original file. Import uses the native bridge's normal draft/dialog write guards.
See [Interchange](INTERCHANGE.md) for supported data and limits.

`app.import_obj(path)` uses JSON-RPC `project.import_obj` with the same path,
project UUID, revision guard, result envelope, and atomic undo behavior as
glTF import. MCP exposes `ezee_import_obj` and supplies its current project
UUID/revision. OBJ geometry/materials are embedded in `scene.import_data`
journal entries, so replay is independent of the source OBJ and MTL files.
The importer retains editable supported polygon loops, per-corner UV/normals,
and a bounded scalar MTL subset. Native bridge writes obey pending draft and
document-dialog guards; OBJ import does not reset render/animation settings.

## Command journals and replay

`app.command_log()` returns the session journal; `app.save_command_log(path)`
exports it atomically. The journal embeds its exact starting project snapshot,
typed command batches, undo/redo events, origin/action metadata, revisions,
content digests, and allocation-state digests. JSON-RPC exposes `command.log`,
`command.log.save`, and `command.log.replay`; MCP exposes `ezee_command_log`,
`ezee_command_log_save`, and `ezee_command_log_replay`.

`ezee replay session.json replayed.ezee` reconstructs a new project and verifies
every event before writing. In-process replay through
`app.replay_command_log(log, dry_run=True)` requires an exact fresh base session.
Dry runs return unchanged live `revision`/`digest` plus
`predicted_revision`/`predicted_digest`. See [Command journals](COMMAND_LOG.md)
for examples, version compatibility, file behavior, and limitations.

## Knife source faces

`app.knife(object_id, cuts)` and `object.knife(cuts)` split explicit convex
planar source faces between existing boundary vertices or fractional boundary
edge points. Sync/async handles, generated `app.commands.mesh_knife(...)`,
CLI batches, and MCP `ezee_execute` use the same `mesh.knife` command. For
example, on the single quad produced by `create_plane(width=2, length=2)`:

```python
plane = app.create_plane("Knife", width=2, length=2)
result = plane.knife([{
    "face_id": 5,
    "start": {"kind": "vertex", "vertex_id": 1},
    "end": {"kind": "edge", "edge": {"from": 2, "to": 4},
            "position": 0.5},
}])
```

Resolve source IDs with `app.object()`/`app.edges()` for an existing object.
An edge fraction is measured from its lower vertex ID, even if `from`/`to`
are reversed, and must lie strictly inside `(0,1)`. Reuse exactly the same
fraction for a shared path point on neighboring faces. Noncrossing chords may
share endpoints. Each split vertex is reused by every incident source face;
neighbor polygons can be replaced with triangles to avoid T junctions.
Per-face UVs, authored corner normals, and material boundaries remain separate;
interior interpolation may change when triangulation changes.

Empty cuts, crossings, boundary-following cuts, degenerate children, and meshes
with shape keys reject atomically. Interior endpoints/intersections, concave
faces, holes, freehand curves, and screen-projected cut-through remain outside
this bounded tool. Inspect `change.face_remap` (including incident neighbors),
`split_edges`/`edge_chains`, and the selected chord edges before the next edit.
Native `ui.knife` opens the staged pointer/numeric tool. See
[Knife / Cut](MODELING_KNIFE.md) and `examples/knife_model.py` for limits,
canonical ordering, history, save/reopen, and replay.

## Dissolve source topology

Use `app.dissolve_edges(object_id, edges)` or
`app.dissolve_vertices(object_id, vertex_ids)` to remove components while
rebuilding the surrounding planar surface. Query source edges/vertices first;
the commands never infer targets from an empty selection. Compatible retained
corner UVs/normals and material slots survive. Incompatible seams, holes,
nonplanarity, or ambiguous unselected divisions reject atomically. Concave or
collinear boundaries may require deterministic replacement triangles, whose
diagonals never recreate the requested dissolved edges. Inspect
`change.face_remap` and the returned selection before the next edit.

Object handles and async handles expose the same methods. Generated wrappers,
CLI batches, MCP `ezee_execute`, and live bridge writes execute the same core
commands. Native `ui.dissolve` opens a preview in Vertex/Edge mode. See
[Dissolve](MODELING_DISSOLVE.md) and `examples/dissolve_model.py` for persistence,
replay, attribute, shape-cage, and modifier behavior.

## Animation and deformation

For texture placement, `object.uv_transform(translation=[0.125, 0],
rotation_degrees=30, scale=[2, 1], pivot=[0.5, 0.5])` edits existing UV0 with
one undoable command. Optional `face_ids` target unique mapped source faces;
omitted/empty IDs mean all mapped faces. Signed scale mirrors UVs. Sync/async
clients, generated `mesh.uv_transform`, CLI batches, and MCP share the same
bounds and atomic errors. See [Textures and UV0](TEXTURES_UV.md).

`object.add_simple_deform(mode="twist", axis="z", angle_degrees=45, length=2)`
adds an editable Bend/Twist/Taper modifier. Its returned handle can key
`simple_deform_angle` or `simple_deform_factor`; sync/async helpers and generated
`modifier.add_simple_deform` share this contract. The explicit local axis,
origin, and length do not depend on changing bounds. Source topology and UVs
remain editable. See [Simple Deform](SIMPLE_DEFORM.md) and
`examples/simple_deform_model.py`.

Supported modifier and shared-material properties also have explicit typed
tracks. For example, `bevel.set_keyframe("bevel_width", 0, 0.025)` and
`bevel.set_keyframe("bevel_width", 24, 0.3)` animate an existing modifier.
Use `app.set_material_keyframe("Paint", "roughness", 0, 0.2)` for a shared
material. Target-based sync/async helpers, generated commands, CLI batches,
MCP, and the live bridge expose set/insert/remove/clear operations.
`app.material(name, frame=...)` reports base/evaluated values and its tracks;
object/scene inspection also includes modifier tracks and evaluated values.
Integer/boolean fields require Step interpolation. See
[Property animation](PROPERTY_ANIMATION.md) and
`examples/property_keying_model.py` for the complete contract and native
schema 22 persistence/replay example (property tracks were introduced in schema 20).

`app.set_frame(frame)` changes the persisted current frame. Use
`app.insert_transform_keyframe(object_id, frame)` to key the current object
transform, or `app.set_transform_keyframe(object_id, frame, transform)` with an
explicit `{translation, rotation_degrees, scale}` value. Tracks are sorted and
sampled with linear or stepped interpolation per key. `app.evaluate(object_id, frame=...)` returns
frame-specific geometry and `app.render(path, frame=...)` renders that frame.

The native editor's Auto-key checkbox is session-local UI state. It does not
change this API or the live bridge: agents should keep using explicit
`animation.insert_transform_keyframe` or `animation.set_transform_keyframe`
commands. Native auto-key edits create or replace exactly one current-frame key,
preserve an existing key's interpolation, and remain protected by the normal
revision, undo, draft, and save guards.

Use `app.set_animation_settings({"frame_start": 0, "frame_end": 120,
"frame_rate": 24})` to persist the playback range and FPS. The same settings
are available as `animation.set_settings` through JSON-RPC and MCP.

Reusable actions and timeline clips are available through the generated typed
surface. `app.commands.animation_add_action(action=...)` persists an
`AnimationAction` containing transform and shape-key tracks;
`animation_duplicate_action` copies it under a new name, and
`animation_add_clip` adds an explicit clamp/loop strip referencing that action.
The same commands are available through CLI batches, JSON-RPC, MCP, and command
journals. `scene.inspect`/`scene.summary` expose the action and clip libraries;
sampling remains read-only through the core evaluation APIs. Native authoring
panels, action property tracks, and a full curve editor remain open.

Additional UV attributes use `app.commands.mesh_named_uv_set(object_id=...,
name="lightmap", faces=[...])` and `mesh_named_uv_clear`. Each face supplies
one UV value per source corner; the command derives and persists a seam table,
is atomic, and participates in revision guards, undo/redo, save/reopen, and
journal replay. `scene.object`/`scene.summary` expose named sets for inspection.
The reserved `uv0` name continues to use the legacy UV0 commands; richer
multi-set editing remains a native-editor follow-up.

The native **KEYFRAME EDITOR** can offset selected keys or scale their times
around an explicit pivot: `destination = pivot + (source - pivot) * scale`.
Negative scales reverse order while retaining exact values and interpolation;
stationary pivot keys are allowed if another selected key changes. This is a
native composition of the existing Remove-key and Set-key commands in one
atomic batch, with history origin `animation.retime_keys`; it adds no scene
command or file field. Agent clients use those same existing batch commands.
Inspect all source snapshots and unselected destination collisions first,
remove the sources before inserting destinations, and honor each Remove-key
command's `0.00001` frame tolerance. See
[Keyframe editing](ANIMATION_KEYFRAMES.md) for `f32` rounding, close-source
removal footprints, no-op rejection, and the shared Save/Cancel guards.

For deformations, `app.add_shape_key(object_id, name)` returns a stable shape-key
ID. `app.set_shape_key_vertices` accepts `{vertex_id, position}` entries and
`app.set_shape_key_keyframe` keys a weight in `[0, 1]`. Shape keys evaluate before
modifiers, and weight zero returns the basis. The command schema also exposes
the complete replace/remove variants for deterministic agents.
See `examples/animation_model.py` for a complete save-and-render workflow.

For joining open geometry, `app.bridge_edge_loops(object_id, edges, spans=1,
twist=0, taper=1.0)` accepts two complete boundary loops from `app.edges()`.
It creates only bridge faces and intermediate vertices, supports unequal loop
counts, and preserves source IDs, UVs, material slots, modifiers, and selection
sets. The generated `app.commands.mesh_bridge_edge_loops(...)` method and MCP
`ezee_execute` expose the same transaction. `app.merge_vertices(...)` remains
the deterministic weld operation; the native Operation panel exposes both
operations with disposable previews.

Use `app.transform_shape_key(object_id, shape_key_id, targets, transform,
space="local", pivot=None)` to move, rotate, or scale components within one
target. `targets` accepts explicit `vertices`, `edges`, or `faces`, using source
IDs. World-space edits use the object's animated transform at the current frame;
the pivot uses the chosen space. The basis, other targets, weights, UVs,
modifiers, and selection remain unchanged. Sparse targets inherit unspecified
positions from the basis. The operation is atomic, undoable, and replayable.
`cube.transform_shape_key(...)`, generated
`app.commands.animation_transform_shape_key(...)`, and MCP `ezee_execute`
expose the same command. Invalid selections or geometry leave the scene intact.

The native Properties **SHAPE KEYS** panel supports Add shape, Edit target,
component transforms, and keyed weights. Isolated target mode blocks live-agent
writes with `ui_busy`, even when no numeric edit is pending. Reads and dry runs
still inspect committed data. Pending offsets participate in Save/dirty tracking;
entering or leaving isolation alone does not modify the document.

## Bevel and modifiers

For component deletion, discover source IDs through `app.object()` and
`app.edges()`, then call `app.delete_vertices(object_id, vertex_ids)`,
`app.delete_edges(object_id, edges)`, or `app.delete_faces(object_id, face_ids)`.
Each returns `{object_id, change}` with removed face/edge/vertex lists. The
`mesh.delete_vertices`, `mesh.delete_edges`, and `mesh.delete_faces` commands
also work through CLI scripts and MCP `ezee_execute`. Component selection is
optional for those explicit commands; `app.select_vertices()` persists a vertex
selection for inspection/undo. See [Component deletion](MODELING_DELETE.md) for
cleanup, empty-object, shape-key, modifier, and rollback rules.

Build the CLI binary with `cargo build --workspace --locked` before running
Python integration tests: `cargo test` builds test executables and can leave
`target/debug/ezee.exe` from an older source version in place.

```python
from ezee import Client

with Client(binary="G:/DEV/EZEE_3D/target/debug/ezee.exe") as app:
    cube = app.create_cube("Chamfered cube")
    bevel = app.add_bevel(cube, width=0.15)
    assert len(app.object(cube)["mesh"]["vertices"]) == 8
    assert app.evaluate(cube)["stats"]["vertices"] == 24

    settings = app.object(cube)["modifiers"][0]
    settings["data"]["show_viewport"] = False
    app.modifier_set(cube, settings)
    assert app.evaluate(cube, "viewport")["stats"]["vertices"] == 8
    assert app.evaluate(cube, "render")["stats"]["vertices"] == 24
    app.modifier_apply(cube, bevel, target="render")
    app.save("G:/DEV/EZEE_3D/artifacts/chamfered.ezee")
```

| Command/query | Contract |
|---|---|
| `scene.freeze_transforms` / `app.freeze_transforms` | Reset object TRS through a final editable XForm, preserving source cage, shape animation, and earlier modifiers. Transform keys require explicit `bake_animation=True`; return `TransformsFrozen` with optional modifier ID and bake status. |
| `scene.reset_transforms` / `app.reset_transforms` | Reset base object TRS without geometry compensation. Transform keys require explicit `clear_animation=True`; return `TransformsReset` with key-clear status. |
| `modifier.add_transform` / `app.add_transform` | Append an XForm with position, intrinsic XYZ degree rotation, and positive scale. Preserve topology/UV/material IDs and transform authored normals correctly. Return a modifier ID. |
| `mesh.detach_faces` / `app.detach_faces` | Move or copy explicit source faces into a new object, retaining object-scoped face/unsplit vertex IDs, corner/material data and compatible animation/stacks. Return `ObjectDetached` with source topology changes and any fan-vertex split mappings; all-face move removes the source. |
| `scene.attach_objects` / `app.attach_objects` | Merge explicit source objects into a target and remove the sources, preserving current placement and resolved materials. Return `ObjectsAttached` with component remaps. Independent source animation/deformation requires explicit `bake_evaluated`. |
| `mesh.merge_vertices` / `app.merge_vertices` | Weld selected source vertices within a positive meter distance; each connected group keeps its lowest stable ID, and the result reports representative selections plus retired vertices/faces/edges. Invalid or non-manifold results reject atomically. |
| `mesh.bevel` / `app.bevel` | Replace source mesh; return created/retired faces, face lineage, and new selection. |
| `mesh.bevel_edges` / `app.bevel_edges` | Chamfer explicit convex source edges, including connected edge runs and complete corners; return `{object_id, change}` with created/removed IDs, retired edges, final face lineage, and new chamfer-face selection. |
| `mesh.bevel_vertices` / `app.bevel_vertices` | Chamfer one or more convex source vertices at an edge distance; an edge with both endpoints selected must be longer than `2 * width + 0.000001`. |
| `mesh.bevel_boundary_vertices` / `app.bevel_vertices(..., boundary=True)` | Round selected convex planar boundary fans inside the existing surface; scalar/custom profiles and optional local clamping return `BevelApplied`. |
| `mesh.bevel_edges_open` / `app.bevel_edges(..., allow_open=True)` | Bevel explicit convex two-face interior edges on an open surface while preserving its existing borders; one-face edges reject. Return `BevelApplied`. |
| `mesh.dissolve_edges` / `app.dissolve_edges` | Remove explicit interior divisions and rebuild compatible planar surface regions; return topology lineage and resulting face selection. |
| `mesh.dissolve_vertices` / `app.dissolve_vertices` | Remove explicit vertices and rebuild planar incident fans or boundary regions, retaining valid surface coverage. |
| `modifier.add_bevel` / `app.add_bevel` | Append enabled Bevel with optional `edge_mask` or `vertex_mask`; empty masks mean all edges. Return its object-local ID. |
| `modifier.add_mirror` / `app.add_mirror` | Append an enabled non-destructive Mirror with `axis="x"`, `"y"`, or `"z"`; optional `bisect`, `merge`, `clipping`, and `merge_distance` settings. Return its object-local ID. |
| `modifier.add_array` / `app.add_array` | Append an enabled non-destructive Array with `count` 1–1000, constant local `offset`, and an optional repeated `object_offset` transform. Return its object-local ID. |
| `modifier.add_solidify` / `app.add_solidify` | Append an enabled non-destructive Solidify shell with positive `thickness` and `offset` in `[-1,1]`. Return its object-local ID. |
| `modifier.add_subdivision` / `app.add_subdivision` | Append an enabled Catmull-Clark modifier with viewport/render `levels` in `0..=4`. Return its object-local ID. |
| `modifier.set` / `app.modifier_set` | Replace the complete typed modifier from `scene.object`; preserve its ID. |
| `modifier.move` / `app.modifier_move` | Move to a zero-based final stack index; reject invalid order atomically. |
| `modifier.remove` / `app.modifier_remove` | Remove by ID and revalidate remaining stack. |
| `modifier.apply` / `app.modifier_apply` | Bake the prefix through an ID for `viewport` or `render`, remove that entire prefix, preserve the suffix. |
| `scene.evaluate` / `app.evaluate` / `ezee_evaluate` | Read object-local derived mesh, statistics, and dependency key without mutation. |

Bevel requires closed manifold input and a finite positive width greater than `0.000001` meters. Edge/all-edge bevel accepts `segments=1..=16` and `profile=0.05..=0.95` (`0.5` circular; one segment flat). Vertex bevel remains `segments=1`, `profile=0.5`. Width offsets each
face boundary in its plane. For `app.bevel_edges(cube, [{"from": 2, "to": 6}],
width=0.3)`, edges must be convex and non-coplanar. Connected edge runs and
complete three-edge corners are processed from the original source topology;
their bisector cuts must affect only the selected neighborhood. Another source
vertex in that fan reaching the plane rejects the whole edit. Distant geometry
elsewhere in the mesh is preserved. Discover source edges first and rediscover them
after bevel. Existing face UV islands interpolate from immutable source faces; new bevel faces
use box projection if the source has UV0. Rounded strips are faceted and corner
patches are planar. Shape keys block destructive topology edits.
Bounded custom profile curves are available through `profile_curve`.
`mesh.bevel_options` and
`mesh.bevel_edges_options` add `miter` (`auto`, `patch`, `sharp`) and
`clamp_overlap`; the returned `BevelApplied` data reports `requested_width`,
`effective_width` and `clamped`. `modifier.add_bevel_options` persists the same
values and optional normalized profile curves in schema 17. Curves have 2–17
points from `[1,0]` to `[0,1]`, strictly decreasing/increasing factors and
clockwise convex turns, with `segments=len(profile_curve)-1`. See
[Bevel profiles](MODELING_BEVEL.md#custom-profile-curves). The sync/async `bevel`, `bevel_edges`, and `add_bevel`
helpers use these additive commands for nondefault options or a custom curve, preserving the
legacy command/result for default calls. Vertex masks require auto/false and no curve.
Those restrictions describe `boundary_mode="closed_only"`, the default.
`boundary_mode="boundary_vertices"` requires an explicit vertex mask and supports
segments, scalar/custom profiles, and local clamping; miter remains Auto.
`boundary_mode="open_interior_edges"` requires an explicit edge mask and supports
the edge options. Empty masks reject in either open-surface mode. Schema 18
persists this policy; older modifiers migrate to `closed_only`. See
[Open-surface bevel](MODELING_BEVEL_BOUNDARY.md) for supported fans and contours.
Narrow faces may reject otherwise positive widths;
reduce width or edit/mute the modifier before changing the source.

For `app.bevel_vertices(cube, [2, 6], width=0.3)`, width is measured along
incident edges. Adjacent selected endpoints are supported if the cuts leave a
positive span. Non-planar higher-valence caps are triangulated, so inspect the
returned `change.selected_faces` rather than assuming one cap face per vertex.
Concave/saddle and open fans reject. Both selected-component operations return
`{object_id, change}`, preserve source UV seams, and reject atomically.

Detach takes source face IDs, a new object name, and optional `copy=True`.
Attach takes an explicit target plus source object IDs. Source mode retains
the target's modifiers, shape keys and transform tracks; attached components
follow the target afterward. `bake_evaluated=True` snapshots every input at the
current frame using `evaluation_target="viewport"` or `"render"`, freezes the
sampled target transform, and clears its stack and animation. It does not weld
coincident points. Both tools support generated methods, async/object handles,
dry runs, journals, and atomic history. See
[Detach and attach](MODELING_OBJECT_COMBINE.md) for ID and data policies.

Modifier masks are independent of live selection and identify components in the
mesh entering that stack position. For the first modifier, discover source IDs
with `app.edges()`/`app.object()`. Later masks must reference components surviving
the earlier stack. Commands canonicalize endpoints and sort masks; duplicates,
zero IDs, and mixed edge/vertex masks reject. A stale active mask fails evaluation
atomically; topology edits and reorder never silently remap or drop IDs.

```python
cube = app.create_cube("Masked edges")
mask = [{"from": 2, "to": 6}, {"from": 5, "to": 6}]
app.add_bevel(cube, .2, segments=6, profile=.5, edge_mask=mask)
settings = app.object(cube)["modifiers"][0]
settings["data"].update(edge_mask=[], vertex_mask=[2, 6], segments=1, profile=.5)
app.modifier_set(cube, settings)
assert app.evaluate(cube)["stats"]["vertices"] == 12
```

Clear both arrays to switch to all-edge behavior. Vertex masks require one
segment and midpoint profile; edge masks support the full bounded range. Masks
are included in the generated CLI/JSON-RPC/MCP schema and the complete typed
`modifier.set` value. Existing commands that omit them retain all-edge behavior.

Mirror reflects the evaluated mesh in object-local space. `bisect=true` keeps
the positive half before reflection, which is the usual symmetric-modeling
workflow; `merge=true` welds vertices on the mirror plane within
`merge_distance` meters. `clipping=true` rejects source geometry that crosses
the plane unless it is bisected first. The modifier reverses mirrored winding
and UV corner order so normals and UV islands remain coherent. `show_viewport`,
`show_render`, and `enabled` apply independently to Mirror just as they do to
Bevel. The source cage stays unchanged until an explicit `modifier.apply`.

```python
mirror = app.add_mirror(
    cube,
    axis="x",
    bisect=True,
    merge=True,
    clipping=True,
    merge_distance=0.001,
)
assert app.evaluate(cube)["stats"]["boundary_edges"] == 0
```

Array duplicates the evaluated mesh in object-local space. `count` includes the
source copy. `offset` adds a constant translation multiplied by the copy index;
`object_offset` is composed repeatedly for each copy and can carry translation,
rotation, and positive scale. Generated component IDs are fresh, source geometry
and UV0 remain unchanged, and visibility/enabled controls work independently for
viewport and render targets.

```python
array = app.add_array(cube, count=3, offset=[2.5, 0.0, 0.0])
assert app.evaluate(cube)["stats"]["vertices"] == 24
```

Solidify builds a shell from each evaluated source face. It triangulates outer
and inner surfaces, reverses the inner winding, and adds side triangles for
every source boundary edge. `offset` controls where the original surface sits
inside the thickness interval: `-1` outer, `0` centered, and `1` inner. Source
geometry and UV0 remain editable; viewport/render visibility and `enabled` are
independent.

```python
solidify = app.add_solidify(cube, thickness=0.1, offset=0.0)
assert app.evaluate(cube)["stats"]["boundary_edges"] == 0
```

Subdivision evaluates Catmull-Clark levels in object-local space. The editable
source remains unchanged; `levels` controls viewport evaluation and
`render_levels` controls render/glTF evaluation. Interior vertices use smooth
face/edge averaging and boundary vertices use the standard cubic boundary rule.
Each level emits fresh derived component IDs and interpolated per-face UV
corners. Evaluated quads can be non-planar; render and export triangulate them
deterministically. Levels are bounded to `0..=4` and both target evaluations
are validated before a command commits.

```python
subdivision = app.add_subdivision(cube, levels=1, render_levels=2)
viewport = app.evaluate(cube, target="viewport")
final = app.evaluate(cube, target="render")
assert viewport["stats"]["faces"] == 24
assert final["stats"]["faces"] == 96
```

`enabled=false` skips both targets. `show_viewport` and `show_render` independently
gate their targets. A skipped modifier in an applied prefix is removed without
affecting baked geometry. Render-target evaluation returns mesh data; use
`app.render` or `ezee_render` to produce an image. Modifier IDs are scoped to an
object. Derived component IDs are not source-editing handles: select using
`scene.object` / `mesh.edges`.

Both target evaluations must succeed before a mutation commits. Errors use
`modifier_evaluation_failed`, `modifier_not_found`, `invalid_argument`, or
`invalid_mesh`; failed batches preserve scene content, revision, selection, IDs,
and history. A dependency key describes the local geometry inputs and target;
the first implementation recomputes geometry rather than caching it.

Schema 12 saves optional base-color texture references, face-corner UV0, current
frame, playback settings, transform tracks, per-key interpolation, shape-key
data, vertex selection, explicit Bevel edge/vertex masks, typed Array and
Solidify modifiers, typed Catmull-Clark Subdivision modifiers, and typed
Weighted Normal modifiers with optional per-face-corner normals. Opening
schemas 1–21 adds defaults in memory; saving writes schema 22, including
ordered material slots, optional face assignments, named component sets, and
the Bevel boundary policy, typed XForm/Simple Deform modifiers, property tracks,
and camera aperture radius/axial focus distance. Opening an older project does
not rewrite its file; legacy cameras retain pinhole rendering with radius `0`
and default focus distance `10`.
Older all-edge modifiers acquire empty masks without changing their evaluated
geometry. See
[Bevel contract](MODELING_BEVEL.md)
and run `python examples/modifier_model.py` for a reproducible workflow.

## Shared PBR materials

`scene.material` / `app.material(name)` / `ezee_material` returns a complete
material and sorted `object_ids` using it, including object users through
material slots. Read that value before replacing it:

```python
values = app.material("Paint")["material"]
values["name"] = "Ocean"
values["roughness"] = 0.3
values["emission_color"] = [0.0, 0.15, 0.3]
values["emission_strength"] = 0.25
app.set_material("Paint", values)  # updates every object assignment on rename
```

| Command | Python method | Behavior |
|---|---|---|
| `material.create` | `create_material(values)` | Create a named material; duplicate names reject. |
| `material.set` | `set_material(old_name, values)` | Replace the complete material and update all users if renamed; name collisions reject. |
| `material.assign` | `assign_material(object_id, name)` | Assign an existing scene material. |
| `material.unassign` | `unassign_material(object_id)` | Return one object to viewport clay. |
| `material.add_slot` | `add_material_slot(object_id, material)` | Append a material to the object's ordered face-slot list. |
| `material.remove_slot` | `remove_material_slot(object_id, slot)` | Remove a slot and return its faces to the object fallback. |
| `material.assign_faces` | `assign_face_material(object_id, face_ids, slot)` | Assign one slot to explicit source faces. |
| `material.clear_faces` | `clear_face_material(object_id, face_ids)` | Clear explicit slots on faces. |
| `material.remove` | `remove_material(name, unassign=False)` | Reject removal while assigned unless explicit unassignment is requested. |

All these commands use the standard atomic batch, revision, dry-run, undo/redo,
and save/reopen path. Slots are ordered per object and faces store a stable
slot index; a face with no explicit slot uses the object's `material` fallback
or viewport clay. Missing names return `material_not_found`. `MaterialChanged`
returns the resulting name and affected object IDs. Complete replacement resets
omitted optional channels to defaults; preserve values by reading first.

Stored RGB values are scene-linear in `[0,1]`; metallic, roughness, and AO are
linear data in `[0,1]`. Emission color is linear RGB, multiplied by finite
strength in `[0,100000]`. The viewport adds emission and multiplies its ambient
term by AO, then applies Reinhard mapping and sRGB encoding. Alpha in the legacy
base-color array is persisted, but preview remains opaque. Base-color image
textures and UV0 are supported; other texture channels, transparency/
transmission, and offline material parity remain roadmap work.

Run `python examples/material_model.py` for a complete verified project workflow,
or run `examples/materials.json` against a fresh CLI cube project.

See [Texture assets and UV0](TEXTURES_UV.md) for the shared schema, sampling rules,
topology propagation, missing-file diagnostics, and complete Python example.

See [Deterministic CPU rendering](RENDERING.md) for camera/light settings,
headless PNG output, render limits, Python/MCP usage, and current preview parity.
