"""Metadata-only parity contracts for Boolean modifiers and controls.

The Rust core owns evaluation, transport, and mutation.  This module mirrors
the stable discovery shapes for synchronous agents, async wrappers, and MCP
schema generators without opening a command or scene mutation path.
"""
from __future__ import annotations

from copy import deepcopy
import math
from typing import Any, Mapping

from .interaction_contract import command_interaction_contract


MODIFIER_CONTRACT_VERSION = 1
DISPATCH_CONTRACT_VERSION = 1
_OPERATIONS = {"union", "intersection", "difference"}
_SPACES = {"target_local", "world"}
_POLICIES = {"diagnostic_only", "require_qualified_output"}
_INTENTS = {"preview", "apply", "reset", "cancel"}


class AgentParityContractError(ValueError):
    """Deterministic malformed or unavailable parity-contract input."""


def _positive_int(value: Any, label: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value <= 0:
        raise AgentParityContractError(f"{label} must be a positive integer")
    return value


def _modifier_record(record: Mapping[str, Any]) -> dict[str, Any]:
    if not isinstance(record, Mapping):
        raise AgentParityContractError("general Boolean modifier must be an object")
    data = dict(record)
    version = data.get("schema_version", 0)
    if isinstance(version, bool) or not isinstance(version, int):
        raise AgentParityContractError("schema_version must be an integer")
    if version > MODIFIER_CONTRACT_VERSION:
        raise AgentParityContractError(f"unsupported general Boolean modifier schema {version}")
    aliases = {
        "id": "modifier_id",
        "target": "target_object_id",
        "operand": "operand_object_id",
        "op": "operation",
        "policy": "evaluation_policy",
    }
    if version == 0:
        for alias, canonical in aliases.items():
            if alias in data and canonical in data and data[alias] != data[canonical]:
                raise AgentParityContractError(
                    f"legacy Boolean modifier fields {canonical} and {alias} disagree"
                )
            if canonical not in data and alias in data:
                data[canonical] = data[alias]
            data.pop(alias, None)
        data.setdefault("name", "General Boolean")
        data.setdefault("frame", 0.0)
        data.setdefault("space", "target_local")
        data.setdefault("evaluation_policy", "diagnostic_only")
        data.setdefault("enabled", True)
        data.setdefault("show_viewport", True)
        data.setdefault("show_render", True)
        data["schema_version"] = MODIFIER_CONTRACT_VERSION

    allowed = {
        "schema_version", "modifier_id", "name", "target_object_id",
        "operand_object_id", "operation", "frame", "space",
        "evaluation_policy", "enabled", "show_viewport", "show_render",
    }
    unknown = sorted(set(data) - allowed)
    if unknown:
        raise AgentParityContractError(f"unknown modifier fields: {', '.join(unknown)}")
    if data.get("schema_version") != MODIFIER_CONTRACT_VERSION:
        raise AgentParityContractError("general Boolean modifier schema must be current")
    modifier_id = _positive_int(data.get("modifier_id"), "modifier_id")
    target = _positive_int(data.get("target_object_id"), "target_object_id")
    operand = _positive_int(data.get("operand_object_id"), "operand_object_id")
    if target == operand:
        raise AgentParityContractError("target and operand object references must be distinct")
    name = data.get("name")
    if not isinstance(name, str) or not 1 <= len(name.strip()) <= 256:
        raise AgentParityContractError("name must contain 1..=256 characters")
    frame = data.get("frame")
    if isinstance(frame, bool) or not isinstance(frame, (int, float)):
        raise AgentParityContractError("frame must be finite and numeric")
    if not math.isfinite(float(frame)) or not 0.0 <= float(frame) <= 1_000_000.0:
        raise AgentParityContractError("frame must be finite and in [0,1000000]")
    operation = data.get("operation")
    if operation not in _OPERATIONS:
        raise AgentParityContractError("operation must be union, intersection, or difference")
    space = data.get("space")
    if space not in _SPACES:
        raise AgentParityContractError("space must be target_local or world")
    policy = data.get("evaluation_policy")
    if policy not in _POLICIES:
        raise AgentParityContractError(
            "evaluation_policy must be diagnostic_only or require_qualified_output"
        )
    for key in ("enabled", "show_viewport", "show_render"):
        if not isinstance(data.get(key), bool):
            raise AgentParityContractError(f"{key} must be boolean")
    return {
        "schema_version": MODIFIER_CONTRACT_VERSION,
        "modifier_id": modifier_id,
        "name": name,
        "target_object_id": target,
        "operand_object_id": operand,
        "operation": operation,
        "frame": float(frame),
        "space": space,
        "evaluation_policy": policy,
        "enabled": data["enabled"],
        "show_viewport": data["show_viewport"],
        "show_render": data["show_render"],
    }


def general_boolean_modifier_contract(record: Mapping[str, Any]) -> dict[str, Any]:
    """Return a canonical, read-only persisted-modifier binding contract."""
    modifier = _modifier_record(record)
    unavailable = [
        "scene_dependency_graph_qualified",
        "propagated_error_certified",
        "output_geometry_qualified",
        "transactional_apply",
    ]
    if modifier["space"] == "world":
        unavailable.append("world_space_dependency_transforms")
    if modifier["evaluation_policy"] == "require_qualified_output":
        unavailable.append("qualified_output_policy")
    return {
        "version": MODIFIER_CONTRACT_VERSION,
        "status": "diagnostic_only",
        "modifier": modifier,
        "binding": {
            "target_object_id": modifier["target_object_id"],
            "operand_object_id": modifier["operand_object_id"],
            "operation": modifier["operation"],
            "frame": modifier["frame"],
            "space": modifier["space"],
        },
        "diagnostic_only": True,
        "evaluation_available": False,
        "publication_available": False,
        "mutation_available": False,
        "unavailable_gates": sorted(set(unavailable)),
    }


def _profile_key(profile: str) -> str:
    normalized = profile.strip().lower().replace("-", "_").replace(" ", "_")
    aliases = {"max": "3ds_max", "three_ds_max": "3ds_max"}
    normalized = aliases.get(normalized, normalized)
    if normalized not in {"3ds_max", "blender", "maya"}:
        raise AgentParityContractError(f"unknown interaction profile {normalized}")
    return normalized


def _normalize_hotkey(value: str) -> str:
    return "".join(value.split()).upper()


def _descriptor_for_alias(alias: str, commands: list[dict[str, Any]]) -> dict[str, Any]:
    normalized = alias.strip().lower()
    for command in commands:
        if normalized in {command["name"], command["agent_invocation"]}:
            return command
    raise AgentParityContractError(f"unknown interaction command or agent alias {alias.strip()}")


def plan_interaction_dispatch(
    profile: str,
    intent: str,
    *,
    agent_invocation: str | None = None,
    hotkey: str | None = None,
) -> dict[str, Any]:
    """Resolve an alias or hotkey into a plan without executing it."""
    profile_name = _profile_key(profile)
    intent_name = intent.strip().lower()
    if intent_name not in _INTENTS:
        raise AgentParityContractError(f"unknown interaction intent {intent_name}")
    agent = agent_invocation.strip() if isinstance(agent_invocation, str) else None
    key = hotkey.strip() if isinstance(hotkey, str) else None
    agent = agent or None
    key = key or None
    if agent is None and key is None:
        raise AgentParityContractError("interaction input must contain an agent alias or hotkey")
    document = command_interaction_contract()
    commands = document["commands"]
    alias_descriptor = _descriptor_for_alias(agent, commands) if agent else None
    hotkey_descriptor = None
    if key:
        normalized = _normalize_hotkey(key)
        matches = [
            command for command in commands
            if normalized in {_normalize_hotkey(value)
                              for value in document["profiles"][profile_name]["bindings"].get(command["name"], [])}
        ]
        if not matches:
            raise AgentParityContractError(
                f"unknown hotkey {key} in profile {profile_name}"
            )
        if len(matches) > 1:
            names = sorted(command["name"] for command in matches)
            raise AgentParityContractError(
                f"hotkey {key} is ambiguous in profile {profile_name}: {','.join(names)}"
            )
        hotkey_descriptor = matches[0]
    if alias_descriptor and hotkey_descriptor and alias_descriptor["name"] != hotkey_descriptor["name"]:
        raise AgentParityContractError(
            f"agent alias {agent} and hotkey {key} resolve to different commands"
        )
    descriptor = alias_descriptor or hotkey_descriptor
    assert descriptor is not None
    if agent and key:
        input_kind = "agent_and_hotkey"
        input_value = f"{agent}|{key}"
    elif agent:
        input_kind = "agent_invocation"
        input_value = agent
    else:
        input_kind = "hotkey"
        input_value = key or ""
    reason = {
        "preview": "preview_execution_unavailable",
        "apply": "transactional_apply_unavailable",
        "reset": "reset_mutation_unavailable",
        "cancel": "cancel_transport_unavailable",
    }[intent_name]
    return {
        "version": DISPATCH_CONTRACT_VERSION,
        "profile": profile_name,
        "intent": intent_name,
        "command": descriptor["name"],
        "agent_invocation": descriptor["agent_invocation"],
        "input_kind": input_kind,
        "input_value": input_value,
        "descriptor_kind": descriptor["kind"],
        "read_only": descriptor["read_only"],
        "execution_available": False,
        "mutation_available": False,
        "unavailable_reasons": sorted(["interaction_dispatcher_unavailable", reason]),
    }


async def async_plan_interaction_dispatch(
    profile: str,
    intent: str,
    *,
    agent_invocation: str | None = None,
    hotkey: str | None = None,
) -> dict[str, Any]:
    """Async parity wrapper for agent event loops; no transport is used."""
    return plan_interaction_dispatch(
        profile,
        intent,
        agent_invocation=agent_invocation,
        hotkey=hotkey,
    )


def parity_contract_schemas() -> dict[str, Any]:
    """Return MCP-compatible input/output schemas for both metadata surfaces."""
    return {
        "general_boolean_modifier": {
            "type": "object",
            "properties": {
                "schema_version": {"type": "integer", "const": 1},
                "modifier_id": {"type": "integer", "minimum": 1},
                "name": {"type": "string", "minLength": 1, "maxLength": 256},
                "target_object_id": {"type": "integer", "minimum": 1},
                "operand_object_id": {"type": "integer", "minimum": 1},
                "operation": {"enum": sorted(_OPERATIONS)},
                "frame": {"type": "number", "minimum": 0, "maximum": 1_000_000},
                "space": {"enum": sorted(_SPACES)},
                "evaluation_policy": {"enum": sorted(_POLICIES)},
            },
            "required": [
                "schema_version", "modifier_id", "name", "target_object_id",
                "operand_object_id", "operation", "frame", "space",
                "evaluation_policy",
            ],
            "additionalProperties": False,
        },
        "interaction_dispatch": {
            "type": "object",
            "properties": {
                "profile": {"enum": ["3ds_max", "blender", "maya"]},
                "intent": {"enum": sorted(_INTENTS)},
                "agent_invocation": {"type": "string"},
                "hotkey": {"type": "string"},
            },
            "required": ["profile", "intent"],
            "additionalProperties": False,
        },
    }


__all__ = [
    "AgentParityContractError",
    "DISPATCH_CONTRACT_VERSION",
    "MODIFIER_CONTRACT_VERSION",
    "async_plan_interaction_dispatch",
    "general_boolean_modifier_contract",
    "parity_contract_schemas",
    "plan_interaction_dispatch",
]
