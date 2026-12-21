# Compact agent scene snapshots

Agents often need to decide whether a modeling edit produced the intended
shape before asking for a full render. `summary()` and `snapshot()` provide a
small, deterministic read path for that review. Both calls are read-only and
operate on the committed scene. A native editor bridge adds an `editor` object
with `dirty`, `pending_drafts`, `pending_document_action`, and
`active_render_jobs`, so an agent can tell whether the returned geometry is
ready for a write.

```python
summary = app.summary(target="viewport", max_objects=64)
snapshot = app.snapshot(target="viewport", max_objects=8,
                        max_vertices=4096, max_edges=8192)
print(summary["bounds"])
for wireframe in snapshot["wireframes"]:
    print(wireframe["object_id"], len(wireframe["vertices"]),
          len(wireframe["edges"]))
```

`target` is `source`, `viewport`, or `render`. Source uses editable component
IDs and the undeformed source cage. The two evaluated targets use evaluated
component IDs. All positions are world-space at `frame` (or the current scene frame). Object
filters can be supplied with `object_ids`, `selected_only`, and
`include_hidden`. `selected_only` means the active object, including when its
components are selected. `max_objects` applies to object metadata and wireframe rows; scene bounds and
total counts still describe every matching object. `max_vertices` and
`max_edges` are global budgets across the returned wireframe payload. The response reports
`returned_*`, `omitted_*`, and `truncated` so an agent never mistakes a
partial picture for a complete mesh.

An empty `object_ids` list means all objects. Explicit IDs must be unique and
exist, with at most 1024 entries; a missing ID produces an error instead of an
incomplete success. The object, selected-only, and visibility filters are
intersected. `include_hidden` defaults to false, so selecting a hidden object
still requires `include_hidden=True`. A scene with no matching vertices has
`bounds: null`. World-space distances are meters, with +Z up.

Defaults are `max_objects=64`, `max_vertices=4096`, and `max_edges=8192`.
The hard caps are 1024 objects, 32768 vertices, and 65536 edges. Explicit
values outside those ranges are rejected before a scene read. A zero geometry
budget is valid when an agent needs only bounds and metadata.

| Parameter | Default | Accepted values |
| --- | --- | --- |
| `object_ids` | `[]` | Up to 1024 unique existing object IDs |
| `selected_only` | `false` | Boolean; restrict to the active object |
| `include_hidden` | `false` | Boolean |
| `target` | `viewport` | `source`, `viewport`, `render` |
| `frame` | Current frame | Finite number from 0 through 1,000,000 |
| `max_objects` | 64 | Integer from 1 through 1024 |
| `max_vertices` | 4096 | Snapshot only; integer from 0 through 32768 |
| `max_edges` | 8192 | Snapshot only; integer from 0 through 65536 |

Unknown fields and wrong types are rejected. An invalid evaluated modifier at
the requested frame reports its normal evaluation error; reads do not suppress
geometry errors or quietly fall back to the source cage.

The summary response contains deterministic scene bounds and compact per-object
statistics. A snapshot contains the summary plus rows of
`[component_id, [world_x, world_y, world_z]]` vertices and `[from_id, to_id]`
edges. Source IDs can be fed back to component-editing commands. Evaluated
IDs are query-only and must never be passed to a source topology command.
IDs remain stable within the returned `id_space`; rediscover them after
topology edits. The wireframe is intentionally all-edge data and does not
perform hidden-line removal. `examples/agent_snapshot_review.py` writes a
small shaded PNG and an isometric SVG that makes this distinction explicit.

Objects, vertices, and canonical edges use stable ascending ID order. An edge
is included only when both endpoint vertices fit in the global budget. Objects
can therefore have empty wireframe rows after a previous object consumes the
budget. `omitted_vertices` and `omitted_edges` include geometry omitted by the
object-row cap as well as the geometry budgets. Snapshot `truncated` covers
either kind of omission; `snapshot.summary.truncated` describes object metadata
omissions only. These are bounded excerpts, without mesh simplification or
uniform edge sampling.

MCP hosts use `ezee_summary` and `ezee_snapshot`. Their descriptions are kept
short for tool discovery; `protocol.describe` and the generated output schemas
contain the complete fields and bounds. The equivalent JSON-RPC methods are
`scene.summary` and `scene.snapshot`, and the CLI exposes `summary` and
`snapshot` commands with `--json`.

Reads do not create history entries, change selection, increment revision, or
include an unapplied native preview. A native bridge remains available while a
draft or document dialog is open, and reports that editor state alongside the
committed result. Resolve `pending_drafts` and `pending_document_action` before
sending a write.

The Python client refreshes its cached project ID and revision from either
read. After another client or a human edits the document, `snapshot()` can
rediscover the current guard before a subsequent write. Bounds and counts
require evaluating every matching object; payload caps limit returned data,
not the cost of evaluating a dense scene.

```powershell
ezee summary scene.ezee --target viewport --max-objects 8
ezee snapshot scene.ezee --object-id 1 --target source --max-vertices 512 --max-edges 1024
```

## Review fixture

```powershell
$env:PYTHONPATH = "python"
python examples/agent_snapshot_review.py `
  --binary target/release/ezee.exe `
  --output artifacts/agent-snapshot-review.ezee
```

The script saves `agent-snapshot-review.ezee`, a deterministic CPU render, a
bounded `.snapshot.json` record, and `agent-snapshot-review.svg`. The portable
Windows build includes the same files under `samples/` and starts the saved
scene with `START_AGENT_SNAPSHOT_DEMO.cmd`.
