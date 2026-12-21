from __future__ import annotations

import asyncio

import pytest

from ezee.agent_parity_contract import (
    AgentParityContractError,
    async_plan_interaction_dispatch,
    general_boolean_modifier_contract,
    parity_contract_schemas,
    plan_interaction_dispatch,
)


def modifier_record() -> dict[str, object]:
    return {
        "schema_version": 1,
        "modifier_id": 8,
        "name": "Agent cut",
        "target_object_id": 2,
        "operand_object_id": 7,
        "operation": "difference",
        "frame": 12.5,
        "space": "target_local",
        "evaluation_policy": "diagnostic_only",
        "enabled": True,
        "show_viewport": True,
        "show_render": True,
    }


def test_modifier_binding_is_canonical_and_unavailable() -> None:
    contract = general_boolean_modifier_contract(modifier_record())
    assert contract["version"] == 1
    assert contract["status"] == "diagnostic_only"
    assert contract["modifier"]["operation"] == "difference"
    assert contract["evaluation_available"] is False
    assert contract["publication_available"] is False
    assert contract["mutation_available"] is False
    assert "transactional_apply" in contract["unavailable_gates"]


def test_schema_zero_aliases_and_world_policy_are_deterministic() -> None:
    legacy = {
        "id": 4,
        "target": 3,
        "operand": 9,
        "op": "union",
    }
    contract = general_boolean_modifier_contract(legacy)
    assert contract["modifier"]["schema_version"] == 1
    assert contract["modifier"]["target_object_id"] == 3
    world = dict(modifier_record(), space="world", evaluation_policy="require_qualified_output")
    world_contract = general_boolean_modifier_contract(world)
    assert "world_space_dependency_transforms" in world_contract["unavailable_gates"]
    assert "qualified_output_policy" in world_contract["unavailable_gates"]


def test_dispatch_sync_async_and_mcp_shapes_match() -> None:
    with pytest.raises(AgentParityContractError, match="ambiguous"):
        plan_interaction_dispatch("max", "preview", hotkey="E")
    sync = plan_interaction_dispatch("blender", "preview", hotkey="Ctrl+B")
    assert sync["command"] == "bevel"
    async_result = asyncio.run(
        async_plan_interaction_dispatch(
            "blender", "apply", agent_invocation="bevel"
        )
    )
    assert async_result["command"] == "bevel"
    assert async_result["execution_available"] is False
    assert async_result["mutation_available"] is False
    schemas = parity_contract_schemas()
    assert set(schemas) == {"general_boolean_modifier", "interaction_dispatch"}
    assert schemas["interaction_dispatch"]["additionalProperties"] is False


def test_dispatch_rejects_conflicts_and_modifier_malformed_input() -> None:
    with pytest.raises(AgentParityContractError, match="different commands"):
        plan_interaction_dispatch(
            "maya", "reset", agent_invocation="bevel", hotkey="Ctrl+E"
        )
    with pytest.raises(AgentParityContractError, match="distinct"):
        general_boolean_modifier_contract(dict(modifier_record(), operand_object_id=2))
    with pytest.raises(AgentParityContractError, match="unknown modifier fields"):
        general_boolean_modifier_contract(dict(modifier_record(), extra=True))
