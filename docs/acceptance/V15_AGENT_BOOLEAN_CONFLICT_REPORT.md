# V15 agent and human Boolean conflict evidence

Date: 2026-11-01

This note records the command-log and human-draft guard evidence for the
disjoint Boolean command. It supplements the broader API and native reports;
it does not change the release gate decision.

## Headless normalized parity

`python/tests/test_boolean_agent_conflict.py` exercises one normalized
`mesh.boolean_union_disjoint` request across the CLI, Python client, and MCP
adapter. The fixture covers:

- dry-run prediction with unchanged inspect state and command journal;
- malformed fields returning `invalid_json` atomically;
- stale optimistic writes returning `revision_conflict` atomically;
- committed output and exported command-log bytes;
- CLI replay against the embedded base with matching content digest and object
  count; and
- MCP command-log dry-run followed by commit with matching predicted and final
  digest.

Headless result:

```text
PYTHONPATH=python python -m unittest python.tests.test_boolean_agent_conflict
Ran 2 tests in 0.464s
OK (skipped=1)
```

The skipped test is the opt-in native bridge case described below. The release
CLI was used for the run.

## Native human-draft guard

With the release native app and bridge enabled, the test creates two cubes from
an agent client, opens a real human-side face-mode/extrude draft, and submits
the same Boolean request from a second client. The committed agent write is
rejected with structured `ui_busy`. Reads and dry-runs remain available: the
dry-run predicts `BooleanUnionApplied` while preserving the digest and the
pending draft. The MCP adapter attached to the same bridge returns the same
`ui_busy` error for commit, accepts dry-run, and reports the unchanged pending
draft.

Native result:

```text
EZEE_BINARY=target/release/ezee.exe \
EZEE_APP_BINARY=target/release/ezee-app.exe \
EZEE_NATIVE_TESTS=1 \
PYTHONPATH=python python -m unittest python.tests.test_boolean_agent_conflict
Ran 2 tests in 2.950s
OK
```

The agent refreshes its optimistic revision after the human UI actions before
submitting the guarded request. This is required because each bridge client
keeps a local revision cache; it does not weaken the server-side guard.

## Gate decision

These tests establish the current normalized command and native draft-conflict
contract for the disjoint Boolean slice. They do not establish generalized
CSG, native OS-input acceptance, screen-reader behavior, presentation FPS,
support policy, or public-alpha readiness. Keep `ui_busy`, native input,
Boolean generalized coverage, sustained fuzzing, support, and public-alpha
gates open until their governing evidence is complete.
