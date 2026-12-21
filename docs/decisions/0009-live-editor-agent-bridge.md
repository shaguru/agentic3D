# 0009: Opt-in live-editor agent bridge

Date: 2026-10-26  
Status: accepted for the development slice.

## Decision

EZEE exposes an explicitly enabled, local-only bridge for agents that need to
work on the document currently open in the native editor. The editor is started
with `--agent-bridge <descriptor.json>`. It binds a random TCP port on
`127.0.0.1`, writes a token-authenticated descriptor atomically, and removes the
descriptor on clean shutdown. The descriptor is the only discovery mechanism;
the Python SDK and MCP adapter never scan ports or attach implicitly.

The native event loop remains the sole owner of the live `Scene`. A bridge
worker only authenticates clients, bounds connections and packet sizes, and
queues JSON-RPC requests. The UI thread drains that queue and routes requests
through the same protocol handler used by the headless service. Therefore a
human and an agent observe the same project UUID, revision, selection,
modifier stack, undo history, and scene digest.

Reads and `dry_run` requests are allowed while the editor has an unapplied
numeric/modifier/material/render/animation draft or a pending document dialog.
Committed writes, undo/redo, save, and open return `ui_busy` until the human
resolves that state. Opening another project also returns `document_dirty` when
the current native document has unsaved changes. These guards prevent an agent
from silently discarding a human's preview or unsaved work.

Still and frame-range renders use a committed scene snapshot on a worker
thread. Rendering cannot mutate the live document or its revision. At most two
agent render jobs run at once; additional jobs return `editor_busy`.

Long-running render jobs use the same snapshot boundary. A client can opt into
`render.job.subscribe`; the UI thread forwards coalesced
`render.job.progress` notifications only to that authenticated client. The
writer is isolated from request replies, bounded to a small progress queue,
and drops intermediate progress when a slow client falls behind. Terminal
status remains available through `render.job.status` and is never inferred
from a dropped notification.

## Why

Headless automation is the default because it is deterministic and easy to
test. A live bridge is useful when a human wants to watch an agent model, inspect
the same viewport, press Undo, or continue manually without exporting and
reopening an intermediate project. Keeping the bridge opt-in, loopback-only,
and token-authenticated preserves the small local application boundary and
avoids silently exposing a listening service.

## Rejected alternatives

- Embedding Python in the UI would increase crash and packaging surface before
  the command protocol is stable.
- A named pipe without a descriptor would make discovery and multi-instance
  selection less explicit across platforms.
- Letting a worker thread mutate `Scene` would race egui drafts, document guards,
  and GPU state.
- Automatically connecting to the most recently opened editor could attach an
  agent to the wrong project and bypass an explicit user choice.
- Rendering the live scene in place would make a preview capable of changing
  revision or consuming a human's draft; snapshots make the boundary explicit.

## Usage contract

```powershell
target/debug/ezee-app.exe --agent-bridge artifacts/ezee-agent.json

$env:PYTHONPATH = "python"
python -m ezee.mcp --bridge artifacts/ezee-agent.json
```

In a Python script, connect with:

```python
from ezee import Client

with Client(bridge="G:/DEV/EZEE_3D/artifacts/ezee-agent.json") as app:
    print(app.inspect())
```

The descriptor contains schema version, transport, protocol, loopback host,
random port, random token, and editor PID. Clients validate the schema,
transport, protocol, loopback host, port, and token, and reject combinations of
`bridge` with a headless binary/project. The native
smoke mode adds `--smoke-agent-bridge` so an integration test can exit after an
agent saves the document; ordinary interactive sessions do not use that flag.

## Evidence and follow-up

`crates/ezee-app/src/agent_bridge.rs` implements the bounded transport; its
tests cover authentication, descriptor collision, shared dispatch, draft/dialog
guards, and clean shutdown. `python/tests/test_live_editor.py` starts the real GPU editor and
verifies two Python clients, MCP, stale revisions, shared undo/redo, masked
Bevel, dirty-open protection, snapshot rendering, push render progress,
save/reopen, and descriptor cleanup. Remote transport, reconnect semantics,
MCP host-side notification forwarding, command-log export, and a generated
public command registry remain separate roadmap items.
