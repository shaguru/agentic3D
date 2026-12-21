# Python modifier and dispatch parity

## Scope

`python/ezee/agent_parity_contract.py` mirrors the Rust metadata boundaries
for persisted generalized Boolean modifiers and shared human/agent controls.
It provides synchronous planning, an async wrapper, and MCP-compatible JSON
schemas without importing or executing the live client transport.

The modifier contract accepts current schema 1 and deterministic schema-0
aliases, validates object references, operation, frame, coordinate space, and
policy, then reports diagnostic-only evaluation with false publication and
mutation capabilities. World-space and qualified-output policies retain their
explicit unavailable gates.

The dispatch planner resolves 3ds Max, Blender, and Maya aliases, agent names,
normalized hotkeys, and Preview/Apply/Reset/Cancel intents. Unknown, ambiguous,
and conflicting inputs raise deterministic `AgentParityContractError` values;
every successful plan remains execution-disabled and mutation-disabled.

## Focused evidence

`python/tests/test_agent_parity_contract.py` covers canonical modifier output,
legacy aliases, world/policy gates, synchronous/async parity, MCP schemas,
dispatch ambiguity/conflict, and malformed modifier refusal. The module is
metadata-only; existing `Client`, `AsyncClient`, and MCP transport files remain
unchanged. Parent integration can later re-export these functions or attach
the schemas to transport discovery after the Rust and Python contracts are
versioned together.
