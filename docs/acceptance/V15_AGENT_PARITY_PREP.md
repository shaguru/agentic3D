# V15 agent/human parity preparation

**Date:** 2026-11-28  
**Status:** one exact native human-draft run is complete; three-profile semantic
parity and the broader accessibility/public-alpha gates remain open.

This note separates evidence that can be established by deterministic tests from
the evidence that requires a person to operate the native editor. It is a
preparation record for the ordered run in
[`V14_NEXT_RUN_PLAN.md`](V14_NEXT_RUN_PLAN.md), not an acceptance sign-off.

## Required ordered sequence

The acceptance run must use one exact native-app build and one attached bridge.
Start with a committed native document and record its project UUID, revision,
content digest, history state, and journal. Then leave a real operation-panel
or numeric native draft unapplied and capture this sequence:

1. Agent read succeeds; committed revision, digest, history, and journal stay
   unchanged.
2. Agent dry-run succeeds with the same unchanged state.
3. Agent commit is rejected with `ui_busy` while the native draft is pending.
4. The person applies a native edit, making the saved agent guard stale.
5. The original agent write is rejected with `revision_conflict` and leaves
   content and history unchanged.
6. The agent reads again, rediscovering the current revision and affected IDs.
7. The agent commits with the fresh guard.
8. The other client performs undo and redo; the agent exports and replays the
   journal; the final content and state digests match.

The request and response transcript, native screenshots, visible status/error
text, project files, and journal must be stored together under a unique run
directory. A dispatched packet or a passing unit test is not a semantic native
pass.

## Evidence matrix

| Step or invariant | Existing evidence | What it proves | Remaining gap |
|---|---|---|---|
| Read (`scene.inspect`, `scene.summary`, `scene.snapshot`) | `crates/ezee-app/src/agent_bridge.rs`: `socket_clients_recover_after_native_draft_conflict_and_replay_only_committed_edits`; `compact_reads_during_native_previews_and_dialogs_use_committed_scene_and_keep_history` | Reads are routed to committed scene data and expose editor guard metadata. Preview geometry does not leak into the read result. | No real native operation panel has been left open while a person observes the read. |
| Dry-run | The same loopback test; `journal_replay_respects_draft_and_dialog_guards_and_keeps_reads_and_dry_runs`; `python/tests/test_agent_workflow.py`; `python/tests/test_command_log.py`; `python/tests/test_component_transforms.py` | Candidate validation returns a prediction while revision, digest, history, and journal remain unchanged. | A dry-run against an actually open native draft still needs a native bridge transcript. |
| `ui_busy` for committed writes | Loopback `socket_clients_recover...`; `draft_and_dialog_guards_preserve_live_content_and_allow_reads_and_dry_runs`; `journal_replay_respects...` | Pending-draft and document-dialog flags reject writes, undo/redo, save/open, and committed replay while reads and dry-runs remain available. | Tests inject `EditorState` flags. They do not establish that a real egui draft sets those flags during a human interaction. |
| `revision_conflict` | Loopback recovery test; `python/tests/test_agent_workflow.py`; `python/tests/test_component_transforms.py`; `python/tests/test_command_log.py` | An old optimistic revision is rejected atomically; the agent can inspect again before retrying. | The stale guard must be produced by a visible human commit in the native editor. |
| Rediscovery | Loopback recovery test reads `scene.snapshot` after the owner commit, replaces `expected_revision`, then commits; `docs/AGENT_WORKFLOW.md` and `docs/AGENT_API.md` prescribe ID/revision rediscovery. | The documented recovery order is executable and checks the new guard before mutation. | Native run must record the actual returned snapshot, affected object/component IDs, and the agent's revised request. |
| Fresh guarded commit | Loopback recovery test commits after rediscovery and checks the renamed object and final digest; Python workflow checks the saved result. | A valid fresh guard commits through the same bridge dispatcher and remains journaled. | Native visual confirmation of the resulting mesh/object and status is still required. |
| Undo/redo from the other client | Loopback recovery test sends `history.undo` and `history.redo` from a second connection; `python/tests/test_command_log.py` and component-transform tests cover SDK history. | History requests share the document guard and restore the expected committed result. | Native run must show the human-visible result and record the revision/digest after each history action. |
| Journal export and replay | Loopback recovery test exports `command.log`, calls `journal.replay()`, and compares serialized scene plus digest; `python/tests/test_command_log.py` covers SDK, CLI, and MCP replay. | The committed sequence is portable and replayable, while rejected writes and dry-runs are absent from the journal. | Native run must bind the journal to the exact attached-editor build and compare its final state after the human edit. |
| Real shared native document | `docs/AGENT_API.md`, `docs/HUMAN_QUICKSTART.md`, and the V14 checklist document the opt-in `--agent-bridge` flow. | The supported product path and guard semantics are specified. | **Open:** no successful semantic native CUA/input run is recorded. The retained `artifacts/native-cua-attempt-v14-20261101.json` reports capture timeouts, window-activation failure, and no acknowledged keyboard/pointer packets. |

## Exact headless workflow record

The canonical Python workflow was run against the current release CLI. The
immutable transcript is
[`artifacts/agent-workflow-v15-final-20261101.log`](../../artifacts/agent-workflow-v15-final-20261101.log),
with the generated project, render, journal, and replayed project beside it.
The observed summary was:

```json
{
  "schema": 21,
  "dry_run_revision": 15,
  "invalid_modifier": "modifier_evaluation_failed",
  "stale_revision": "revision_conflict",
  "render_cancel": "cancelled",
  "digest": "e5c196095ed57afa73074ad229836975b40370b2668d0902b56ecf29b5ebfbe4"
}
```

This record proves the separate headless workflow and its recovery paths. It
does not prove `ui_busy`: that response requires an attached native editor with
a real unapplied human draft.

## Interpretation rules

- The loopback tests are strong contract evidence for the bridge dispatcher and
  state guards. They use a real socket transport in several cases, but their
  `EditorState` is supplied by the test owner rather than generated by a live
  native panel.
- Python, CLI, and MCP tests establish headless agent behavior and journal
  portability. They do not establish keyboard delivery, visible focus, native
  panel semantics, screen-reader output, or human/agent timing.
- A screenshot of a window, a sent Windows packet, an AccessKit tree, or a
  focused process is useful preflight evidence only. The acceptance record must
  show the resulting visible state and the matching protocol state.
- Keep `agent_human_parity` and `public_alpha_gates_complete` false until the
  ordered native sequence has a named reviewer and an immutable artifact set.

## Native run capture template

```json
{
  "candidate": {"package": "", "app_sha256": "", "cli_sha256": ""},
  "host": {"windows": "", "gpu": "", "driver": "", "scale_percent": 100},
  "bridge_descriptor": "",
  "profile": "3ds Max | Blender | Maya",
  "initial": {"project_id": "", "revision": 0, "digest": "", "journal_entries": 0},
  "steps": [
    {"step": "read_during_draft", "result": "success", "revision_unchanged": true},
    {"step": "dry_run_during_draft", "result": "success", "revision_unchanged": true},
    {"step": "commit_during_draft", "error": "ui_busy"},
    {"step": "stale_commit_after_human_edit", "error": "revision_conflict"},
    {"step": "rediscover_and_commit", "result": "success"},
    {"step": "undo_redo_and_replay", "result": "success", "digest_equal": true}
  ],
  "human_visible_artifacts": [],
  "transcript": "",
  "reviewer": "",
  "status": "open"
}
```

The three keymap profiles may share the same bridge sequence, but each profile
needs its own native run record if the human workflow or visible semantics are
being claimed as equivalent.

## Native bridge draft conflict — 2026-11-28

- [x] Run the opt-in real native bridge conflict test against the target-next
  release app and verify `ui_busy` for committed Python/MCP writes during a
  pending draft, with reads and dry-runs still available.
- [x] Complete one ordered conflict sequence with a human-operated native
  Extrude panel, visible Apply, stale revision recovery, undo/redo, and journal
  replay. The final native/replay state is revision `22` with digest
  `63f5aa3754f1fe19effbb54e922b6707ca7c6dc07ab6b014e686b9220455b281`.
- [ ] Repeat the semantic workflow for each keymap profile before claiming
  three-profile equivalence, and finish the separate accessibility and expert
  review gates.

Compact evidence: `artifacts/native-cua-resume-20261128b/final-evidence.json`.
The native process had already closed when the wind-down pass began;
`replayed.ezee` is retained as the compact final-state artifact.
