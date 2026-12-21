# 0010 — Versioned session command journals

Date: 2026-10-26

Status: implemented development contract.

## Decision

Record successful command batches, undo, and redo as ordered session events in
the shared Rust scene engine. Capture the starting project snapshot on the first
commit, and export it with application/schema/registry versions, origin/action
labels, revisions, content digests, allocation-state digests, and final state.

The journal stays outside the project schema. Opening a project starts a new
session, consistent with the existing session-only undo stack. Save does not
reset the journal. Rejected writes, failed batches, and dry runs add no events.

## Rationale

A flat list of commands cannot reproduce a session that contains undo and a
subsequent branch: object/component/modifier/shape-key IDs are never reused after
undo. Journaling history events preserves those allocation watermarks. Embedding
the initial project snapshot permits standalone CLI reconstruction without a
separate base-file dependency. Texture files remain external assets.

Replay runs against a candidate and checks every event before installing it.
In-process replay requires an exact fresh base session and the normal revision
guard; it preserves transaction boundaries and the target's project path.
Native drafts/dialogs reject committed replay while reads and dry runs remain
available. CLI replay reconstructs a separate project with atomic no-clobber
output. Journal export also uses an atomic no-clobber file replacement unless
overwrite is explicit.

## Alternatives and consequences

Persisting the full undo stack inside `.ezee` would increase every project file
and require a project-schema change. Capturing only the remaining undo branch
would lose retired allocation IDs and the actions that produced them. Both were
rejected for this slice.

Origin labels are caller-supplied provenance, not authentication. Strict version
checks and state verification favor reproducibility over best-effort migration.
The journal is currently unbounded and synchronous; streaming, compaction,
progress/cancellation, and cross-version migration remain future work.

## Evidence

`crates/ezee-core/tests/command_log.rs`, `python/tests/test_command_log.py`,
the all-command registry replay fixture, the native draft/dialog unit test,
and `python/tests/test_live_editor.py` cover the public boundary.
