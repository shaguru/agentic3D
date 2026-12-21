# Agent Boolean preview boundary

## Scope

The synchronous and asynchronous Python clients and MCP adapter now expose a read-only generalized Boolean
preflight for agent workflows. It is deliberately an eligibility and state
stability report, not a Boolean geometry operation.

`Client.boolean_preview(left_object_id, right_object_id, operation="union",
target="source", frame=None)` validates the two selected source/evaluated
objects through the existing `mesh.diagnostics` transport. It captures the
project/revision/content digest before and after the two reads and returns
`stable: true` only when those guards are unchanged. It never allocates mesh
IDs, writes scene state, adds a modifier, changes history, or constructs a
Boolean result.

`AsyncClient.boolean_preview(...)` is the awaitable counterpart and delegates
through the same synchronous protocol client in its worker thread, preserving
the same validation, revision/digest guard, and diagnostic-only payload.

The MCP tool `ezee_boolean_preview` has the same operation (`union`,
`intersection`, or `difference`) and target (`source`, `viewport`, or `render`)
inputs. Its output schema requires `status: "diagnostic_only"`,
`qualified: false`, `output_geometry_qualified: false`, and
`propagated_error_certified: false`. This keeps agents from mistaking a
diagnostic preflight for the still-unqualified generalized CSG kernel.

## Evidence

- `python/tests/test_boolean_api.py` covers stable read-only behavior, all
  explicit false qualification flags, unchanged revision/digest, and local
  validation of operation/target/object arguments.
- `python/tests/test_mcp.py` validates tool annotations/schema and exercises a
  live two-object preview through the MCP adapter.
- Focused command: `PYTHONPATH=python python -m unittest
  python.tests.test_boolean_api.BooleanApiParityTests.test_read_only_general_boolean_preview_reports_guard_without_publication
  python.tests.test_boolean_api.BooleanApiParityTests.test_general_boolean_preview_rejects_mutating_or_invalid_requests_locally
  python.tests.test_mcp.MCPIntegrationTests.test_boolean_preview_tool_is_read_only_and_explicitly_unqualified`
- `python/tests/test_async_client.py` adds read-only payload and local argument
  validation coverage for the async client.

The preview remains a public agent-facing boundary only. A publishable
generalized Boolean command or modifier requires the separate numerical,
scene-transaction, and output-certification gates.
