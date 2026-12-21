# Agent Boolean contract boundary

Prepared: 2026-11-04. Status: **read-only metadata boundary implemented**.

The synchronous `Client.boolean_preview_contract()` and asynchronous
`AsyncClient.boolean_preview_contract()` methods expose the generalized Boolean
preview contract without opening a scene or issuing a scene read. The contract
names the supported operations (`union`, `intersection`, and `difference`),
targets (`source`, `viewport`, and `render`), required and optional inputs,
the project/revision/digest stability guards, and the explicit false
qualification flags.

The metadata also declares the next workflow gates explicitly. The preview
capability is available, read-only, and diagnostic-only. Modifier and Apply
capabilities are unavailable until `propagated_error_certified`,
`output_geometry_qualified`, `scene_dependency_graph_qualified`, and
`transactional_apply` are all satisfied. These fields are discovery metadata;
they do not authorize a mutation or imply that any gate has passed.

MCP exposes the same metadata through `ezee_boolean_contract`. Its tool
annotation is read-only and non-destructive, its input is empty, and its
output schema requires the diagnostic-only status, false qualification/effect
flags, and non-empty limitations. This gives an agent a discovery step before
it selects object IDs for `ezee_boolean_preview`.

The endpoint does not construct geometry, allocate IDs, add a modifier, change
history, or publish a result. It does not widen the existing generalized
Boolean preview boundary or claim numerical qualification.

Focused validation:

- `python.tests.test_boolean_api`
- `python.tests.test_async_client`
- `python.tests.test_mcp`
- **25 tests passed, 0 failed**

The focused contract assertions also verify that the unavailable modifier and
Apply capabilities are represented in sync, async, and MCP metadata without a
scene read.
