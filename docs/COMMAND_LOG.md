# Command journals

EZEE keeps a command journal for the current process session. It is an audit
and replay artifact, not hidden project state. The `.ezee` format deliberately
does not serialize the journal or undo stack, so reopening a project starts a
fresh session.

Each journal contains:

- the application, project-schema, and command-registry versions;
- the complete exact base project snapshot;
- every committed command batch, undo, and redo event;
- the caller-supplied `origin.client` and `origin.action` strings;
- before/after revisions and visible content digests; and
- before/after state digests that include allocation watermarks.

The state digest is needed because content digests intentionally ignore retired
ID watermarks. A replay that only looks at geometry could allocate a different
component ID after an undo. Journal replay checks both.

## Export

Python:

```python
from ezee import Client

with Client(binary="target/debug/ezee.exe") as app:
    app.create_cube("Logged")
    app.save_command_log("G:/tmp/session.json")
```

The JSON-RPC equivalents are `command.log` and `command.log.save`. The save
request includes `project_id`, `expected_revision`, `path`, and optional
`overwrite: true`. MCP exposes the same operations as
`ezee_command_log` and `ezee_command_log_save`.

Export is atomic and refuses to overwrite an existing file by default.

## Replay

The portable path reconstructs a new project from the embedded base snapshot:

```powershell
target/debug/ezee.exe replay G:/tmp/session.json G:/tmp/replayed.ezee
target/debug/ezee.exe replay G:/tmp/session.json G:/tmp/replayed.ezee --dry-run
```

Use `-` as the journal path to read stdin. A dry run verifies the complete
journal and reports the predicted result without creating or changing the
target. The normal command refuses to replace an existing project.

An already-running headless or native session can use
`app.replay_command_log(log, dry_run=True)` or JSON-RPC `command.log.replay`.
That target must be the exact fresh base snapshot: no edits, undo entries, redo
entries, or prior journal events are allowed. Dry runs leave the live revision,
digest, history, and journal unchanged. A committed replay becomes one normal
replayable session with undo/redo available. Native draft and document-dialog
guards reject committed replay while allowing dry-run verification.

Replay fails atomically for changed versions, project identity, command order,
invalid origin fields, revisions, content, allocation state, or final state. This is
intentional: agents should inspect and recover rather than blindly retrying a
possibly divergent mutation.

## Current limits

- Origin strings are caller-supplied descriptions, not authenticated identities
  or a tamper-proof audit signature. Python, MCP, and native adapters supply
  defaults; direct Rust calls use `core` unless given an explicit origin.
- This development format requires matching application, registry, and schema
  versions. Use the same build for reproduction; a digest mismatch aborts
  replay. There is no cross-version journal migration yet.
- Journals record committed scene changes. Viewport camera moves, keymap/tool
  preferences, queries, draft previews, file saves, and render jobs are outside
  this journal. Failed operations and dry runs add no events.
- Texture files are referenced, not packed. Keep assets beside the reconstructed
  project using the expected relative paths to reproduce its rendered appearance.
- The entire session journal stays in memory even when the undo stack reaches
  its 200-transaction limit. Pagination, compression, and pruning are future work.
  Replay is synchronous and native requests retain the 8 MiB packet limit; use
  CLI replay for larger logs.

