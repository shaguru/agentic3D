# Agent Boolean mutation-readiness boundary

Prepared: 2026-11-05. Status: **read-only guard diagnostics implemented**.

`Client.boolean_apply_preflight()` and its asynchronous/MCP counterparts now
report the guards a future transactional Apply must satisfy: project identity,
expected revision, expected content digest, allocator watermark, and history
state. Revision and digest can be supplied by an agent and are marked satisfied
only when they remain current through the read-only preview. Allocator and
history guards remain explicitly unsatisfied because the diagnostic boundary
does not expose or reserve those mutation resources.

The response includes a `mutation_guards` object with a boolean and stable reason
for each guard. `dry_run` remains required to be true; stale revisions return
before preview evaluation, and invalid digest inputs are rejected locally. All
geometry, ID, modifier, and history effects remain false. The MCP schema
requires the same fields and validates the live response.

This is readiness metadata only. It does not authorize a generalized Boolean
modifier or Apply, reserve IDs, create a transaction, or mutate scene state.

Focused assertions cover synchronous, asynchronous, and MCP paths, including
current revision/digest guards, unavailable allocator/history guards, stable
scene state, and schema validation.
