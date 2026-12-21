# Agent Boolean Apply preflight boundary

Prepared: 2026-11-05. Status: **read-only dry-run boundary implemented**.

The synchronous `Client.boolean_apply_preflight()` and asynchronous
`AsyncClient.boolean_apply_preflight()` methods validate the selected objects,
operation, target, frame, and optional expected revision. They run the existing
read-only Boolean preview when the revision guard is current, then return an
explicit `unavailable` report with `diagnostic_only: true`, `dry_run: true`, and
`can_apply: false`. Every required numerical, output, scene-dependency, and
transactional gate is reported unsatisfied until the corresponding evidence is
qualified. A stale expected revision returns a deterministic guard-mismatch
report without attempting preview evaluation.

The report includes the before/after scene guard, nested diagnostic preview
when available, required gate names, per-gate reasons, and effects that are all
false for geometry construction, ID allocation, modifier insertion, and
history changes. Passing `dry_run=False` is rejected locally before transport.
The implementation does not add a command, modifier, scene mutation, or
allocator path.

MCP exposes the same boundary as `ezee_boolean_apply_preflight`. Its input
schema requires the object pair and constrains `dry_run` to `true`; its output
schema fixes the unavailable/diagnostic/false-effect contract and validates the
live response. The tool is annotated read-only and non-destructive.

Focused validation:

- `BooleanApiParityTests.test_boolean_apply_preflight_is_dry_run_only_and_preserves_scene`
- `AsyncClientIntegrationTests.test_async_boolean_apply_preflight_is_unavailable_and_read_only`
- `MCPIntegrationTests.test_mcp_read_output_schemas_validate_live_payloads`
- **3 tests passed, 0 failed**

This boundary prepares a future transactional Apply workflow; it does not claim
that a generalized Boolean modifier or Apply operation is available.
