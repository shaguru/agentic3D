from __future__ import annotations

from ezee.interaction_contract import (
    INTERACTION_CONTRACT_VERSION,
    command_interaction_contract,
)


COMMANDS = ["bevel", "extrude", "loop", "inset", "transform", "boolean_preview"]


def test_contract_is_versioned_and_metadata_only() -> None:
    document = command_interaction_contract()
    assert document["version"] == INTERACTION_CONTRACT_VERSION == 1
    assert document["status"] == "descriptor_only"
    assert document["read_only"] is True
    assert document["execution_available"] is False
    assert document["mutation_available"] is False

    entries = document["commands"]
    assert [entry["name"] for entry in entries] == COMMANDS
    assert all(not entry["execute_available"] for entry in entries)
    assert all(not entry["mutation_available"] for entry in entries)
    preview = next(entry for entry in entries if entry["name"] == "boolean_preview")
    assert preview["read_only"] is True
    assert preview["agent_invocation"] == "boolean_preview"


def test_profiles_cover_every_command_and_are_explicitly_proposed() -> None:
    document = command_interaction_contract()
    assert set(document["profiles"]) == {"3ds_max", "blender", "maya"}
    for profile in document["profiles"].values():
        assert profile["status"] == "proposed_compatibility"
        assert list(profile["bindings"]) == COMMANDS
        assert all(profile["bindings"][command] for command in COMMANDS)


def test_returned_contract_isolated_from_the_next_discovery() -> None:
    first = command_interaction_contract()
    first["commands"].clear()
    first["profiles"]["blender"]["bindings"]["bevel"].append("Alt+B")

    second = command_interaction_contract()
    assert [entry["name"] for entry in second["commands"]] == COMMANDS
    assert second["profiles"]["blender"]["bindings"]["bevel"] == ["Ctrl+B"]
