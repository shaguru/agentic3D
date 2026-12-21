# 0017: Disposable modeling previews and atomic commits

Date: 2026-10-27

Status: implemented for parameter-driven Extrude, Inset, Loop cut, selected
edge/vertex Bevel, and Bevel all-edges.

## Decision

The native Operation panel evaluates its command with `Scene::preview_commands`.
The candidate is disposable, validated through the same topology and modifier
rules as a committed transaction, and cached by project UUID, revision, frame,
and serialized command. Previewing does not reserve IDs or add revisions,
history, journal entries, or selection changes to the committed document.

Apply executes the command once and closes the panel so the committed result is
visible without immediately showing a second operation. Cancel / Close and
Escape discard the candidate. Undo/Redo while the panel is open first cancels
the operation. Reset restores only the active operation's default parameters.
Mode/tool changes and other native scene edits discard the candidate. Invalid
previews clear the previous candidate and show the committed mesh with the error.

Source picking, vertex markers, and transform gizmos pause during preview,
because candidate topology IDs have not been committed. Navigation and framing
continue to work. Other numeric drafts suspend preview evaluation. Users can
disable Preview in viewport for expensive meshes and commit through Apply.

An enabled preview participates in document dirty tracking and the existing
Save/Discard/Cancel guard. Native Save includes the exact command in the atomic
save transaction. A failed validation or disk write preserves the preview,
live document, journal, and history. Saving with Preview disabled saves committed
content and other existing drafts, leaving modeling parameters unapplied.

Live-agent writes return `ui_busy` while an enabled candidate is pending.
Reads, diagnostics, dry runs, and agent renders continue to inspect committed
geometry. Native Render PNG asks the user to Apply or cancel the candidate.

## Evidence and limits

Operation-panel tests compare every preview path to committed geometry and IDs,
verify cancellation with a redo branch, replace cached previews across project
and parameter changes, and reject geometry/modifier failures without stale
viewport candidates. `--smoke-operation-panel` exercises 18 tool/mode/profile
cases through production native handlers, checking dirty state, agent guards,
framing, Apply/Undo/Redo, failed Save retention, and Save/reopen. The Vulkan
capture is `docs/images/modeling-preview.png`.

These are parameter previews. Hover placement, direct mesh dragging, loop slide,
and asynchronous progress/cancellation remain open. Evaluation runs synchronously
when parameters change; there is no large-scene latency claim. The Windows
Computer Use helper timed out capturing the running test window, so native OS
input delivery is not established by this milestone.
