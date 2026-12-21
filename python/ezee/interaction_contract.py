"""Metadata-only human/agent modeling command contract.

The executable scene-command and native-action registries remain separate
execution surfaces. This module gives agents and UI code one small, stable
vocabulary for familiar modeling tools and three proposed shortcut profiles.
It never dispatches a command and all execution/mutation capabilities are
explicitly false.
"""
from __future__ import annotations

from copy import deepcopy
from typing import Any


INTERACTION_CONTRACT_VERSION = 1

_COMMANDS: tuple[dict[str, Any], ...] = (
    {
        "name": "bevel",
        "kind": "modeling",
        "agent_invocation": "bevel",
        "registry_names": ["mesh.bevel", "mesh.bevel_options", "ui.bevel"],
        "read_only": False,
        "execute_available": False,
        "mutation_available": False,
    },
    {
        "name": "extrude",
        "kind": "modeling",
        "agent_invocation": "extrude",
        "registry_names": ["mesh.extrude", "mesh.extrude_options", "ui.extrude"],
        "read_only": False,
        "execute_available": False,
        "mutation_available": False,
    },
    {
        "name": "loop",
        "kind": "modeling",
        "agent_invocation": "loop_cut",
        "registry_names": [
            "mesh.loop_cut",
            "mesh.loop_cut_multiple",
            "mesh.loop_cut_offset",
            "ui.loop_cut",
        ],
        "read_only": False,
        "execute_available": False,
        "mutation_available": False,
    },
    {
        "name": "inset",
        "kind": "modeling",
        "agent_invocation": "inset",
        "registry_names": ["mesh.inset", "mesh.inset_options", "ui.inset"],
        "read_only": False,
        "execute_available": False,
        "mutation_available": False,
    },
    {
        "name": "transform",
        "kind": "transform",
        "agent_invocation": "transform",
        "registry_names": ["scene.transform", "ui.move", "ui.rotate", "ui.scale"],
        "read_only": False,
        "execute_available": False,
        "mutation_available": False,
    },
    {
        "name": "boolean_preview",
        "kind": "preview",
        "agent_invocation": "boolean_preview",
        "registry_names": ["general_boolean_preview"],
        "read_only": True,
        "execute_available": False,
        "mutation_available": False,
    },
)

_PROFILES: dict[str, Any] = {
    "3ds_max": {
        "label": "3ds Max",
        "status": "proposed_compatibility",
        "bindings": {
            "bevel": ["Ctrl+B"],
            "extrude": ["E"],
            "loop": ["Ctrl+R"],
            "inset": ["I"],
            "transform": ["W", "E", "R"],
            "boolean_preview": ["Ctrl+Shift+B"],
        },
    },
    "blender": {
        "label": "Blender",
        "status": "proposed_compatibility",
        "bindings": {
            "bevel": ["Ctrl+B"],
            "extrude": ["E"],
            "loop": ["Ctrl+R"],
            "inset": ["I"],
            "transform": ["G", "R", "S"],
            "boolean_preview": ["Ctrl+Shift+B"],
        },
    },
    "maya": {
        "label": "Maya",
        "status": "proposed_compatibility",
        "bindings": {
            "bevel": ["Ctrl+B"],
            "extrude": ["Ctrl+E"],
            "loop": ["Ctrl+Shift+X"],
            "inset": ["I"],
            "transform": ["W", "E", "R"],
            "boolean_preview": ["Ctrl+Shift+B"],
        },
    },
}


def command_interaction_contract() -> dict[str, Any]:
    """Return a fresh descriptor document for humans, scripts, and agents.

    A deep copy prevents a caller from changing the process-wide contract by
    mutating a returned nested profile or command list.
    """
    return deepcopy(
        {
            "version": INTERACTION_CONTRACT_VERSION,
            "status": "descriptor_only",
            "read_only": True,
            "execution_available": False,
            "mutation_available": False,
            "commands": list(_COMMANDS),
            "profiles": _PROFILES,
            "profile_policy": {
                "user_overrides": True,
                "conflicts": "reject_and_explain",
                "bindings_are_defaults": True,
                "native_execution": "separate_registry",
            },
        }
    )


__all__ = ["INTERACTION_CONTRACT_VERSION", "command_interaction_contract"]
