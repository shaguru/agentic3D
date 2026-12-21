# Canonical agent workflow

`examples/agent_workflow.py` is the reference workflow for Codex-style and
Claude Code-style automation. It uses the same documented Python SDK that an
agent host can launch, and it deliberately checks the result after every
meaningful mutation.

From a checkout:

```powershell
$env:PYTHONPATH = "python"
python examples/agent_workflow.py `
  --binary target/release/ezee.exe `
  --output artifacts/agent-workflow.ezee
```

From an extracted Windows package, replace the binary with `./ezee.exe`. The
script writes four artifacts beside the project:

| Artifact | Purpose |
|---|---|
| `agent-workflow.ezee` | Saved scene containing modeling, PBR, modifier, and animation data |
| `agent-workflow.png` | Deterministic CPU render of frame 6 |
| `agent-workflow.command-log.json` | Versioned journal that records the exact operations and digests |
| `agent-workflow-replayed.ezee` | Fresh project reconstructed from the journal |

The workflow is intentionally small but crosses the whole agent gate:

1. Read `protocol.compatibility` (through `Client.compatibility()`), so the
   agent knows the project, command, journal, and transport versions before it
   mutates anything.
2. Create a cube, inset its top face, extrude the inset region, and add a
   three-segment Bevel modifier.
3. Create and assign a PBR material, add a project-relative texture reference,
   and author box-projection UVs. The texture is intentionally missing so the
   asset diagnostic path is exercised without hiding a failure.
4. Add a shape-key deformation and transform keyframes, then evaluate frame 6.
5. Run a modifier dry-run and verify that the digest and revision are unchanged.
6. Save, render, export the command journal, replay it in a fresh service, and
   compare the final digest.
7. Request an invalid modifier, a stale-revision write, and an immediate
   render cancellation. Each failure is checked for a structured error or a
   terminal cancellation state, and the scene is verified to remain intact.

Agents should use the same recovery pattern for every mutation:

1. Call `scene.inspect` (or `ezee_inspect`) and retain the project UUID and
   revision.
2. Resolve component IDs with `scene.object`, `mesh.edges`, or
   `ezee_object`/`ezee_edges`; never assume an array position survives a
   topology edit.
3. Use `dry_run` for an expensive or destructive batch when the command
   supports it.
4. On `revision_conflict`, inspect again and rediscover IDs before retrying.
   A timeout may have committed the operation, so reconnect and inspect rather
   than blindly replaying it.
5. On validation or evaluation failure, compare the digest and revision with
   the preflight values. Failed batches are atomic and should not require an
   undo to recover.
6. Save to an explicit path, then render or inspect the saved result. Export
   the command log when a handoff or audit trail is useful.

The MCP adapter exposes the same workflow through `ezee_inspect`,
`ezee_execute`, `ezee_assets`, `ezee_render_start`/`ezee_render_job`,
`ezee_command_log_save`, and `ezee_command_log_replay`. An MCP host can follow
the numbered sequence without using the native UI or screen coordinates. The
Python script is the executable fixture used by the regression suite; the MCP
contract is covered by the integration tests in `python/tests/test_mcp.py`.

## Generated-surface preflight

Codex and Claude Code should run this read-only preflight before choosing a
workflow. It checks the installed binary's compatibility document, the
combined registry, and the generated Python/native-action names without
mutating a scene. It is deliberately deterministic: a stale binary, stale
generated facade, changed registry count, missing schema, or unexpected
modifier metadata fails immediately. Set `EZEE_BINARY` to the exact binary
that the agent will use; do not silently fall back to a different build.

PowerShell:

```powershell
$env:PYTHONPATH = "python"
$env:EZEE_BINARY = (Resolve-Path target/release/ezee.exe).Path
@'
import json, os
from ezee import Client
from ezee.actions import ACTION_NAMES
from ezee.commands import Commands

binary = os.environ["EZEE_BINARY"]
with Client(binary) as app:
    compatibility = app.compatibility()
    registry = app.registry(include_schemas=True)
    assert compatibility["public_registry"]["version"] == registry["version"] == 1
    assert registry["counts"] == {"commands": 112, "actions": 59, "entries": 171}
    entries = registry["entries"]
    assert len(entries) == registry["counts"]["entries"]
    command_names = {
        entry["name"] for entry in entries if entry["kind"] == "scene_command"
    }
    action_names = {
        entry["name"] for entry in entries if entry["kind"] == "native_action"
    }
    assert len(command_names) == registry["counts"]["commands"]
    assert set(ACTION_NAMES) == action_names
    required = {"input_schema", "command_schema", "output_schema", "docs"}
    for entry in entries:
        assert required <= entry.keys(), entry["name"]
        if entry["kind"] == "scene_command":
            assert callable(getattr(Commands, entry["python_method"])), entry["name"]
        elif entry["kind"] == "native_action":
            assert entry["execution_method"] == "native.action", entry["name"]
        else:
            raise AssertionError(entry["name"])
    modifier_types = {
        "bevel", "mirror", "array", "solidify", "subdivision",
        "simple_deform", "transform", "weighted_normal", "boolean",
    }
    for entry in entries:
        metadata = entry.get("modifier_metadata")
        if entry["name"].startswith("modifier."):
            assert metadata is not None, entry["name"]
            if metadata["scope"] == "type":
                assert metadata["modifier_type"] in modifier_types, entry["name"]
                assert metadata["category"] in {
                    "geometry", "deformation", "transform", "normals_surface", "boolean"
                }, entry["name"]
    before = app.inspect()
    assert app.inspect() == before
print(json.dumps({"status": "pass", "registry": registry["counts"]}, sort_keys=True))
'@ | python -
```

The equivalent POSIX invocation is `python - <<'PY'` followed by the same
Python body and a closing `PY`. This check does not prove native OS input,
screen-reader behavior, expert preset acceptance, or the availability of a
live editor bridge. Headless `Client.native_action(...)` calls should return
`bridge_required`; use an explicit `Client(bridge=...)` only when a live editor
workflow is intended. A failed check is evidence that the selected binary and
generated Python/API files are not a matched set; inspect the binary, rerun
generation with `python tools/generate_commands.py --check`, and stop before
issuing writes.

## Choosing a transport

Use the synchronous Python client for a short, ordered script such as the
reference workflow. Use `AsyncClient` when an agent must keep its event loop
responsive while waiting for a render job; it preserves the same revision and
failure contracts and never retries a possibly committed write implicitly. Use
MCP when the host requires tool schemas: start `python -m ezee.mcp --binary
<path>` for a headless document or `python -m ezee.mcp --bridge <agent.json>`
for the focused native editor. In all three transports, inspect first, pass the
returned project ID and revision, and rediscover IDs after a revision conflict
or uncertain timeout.

