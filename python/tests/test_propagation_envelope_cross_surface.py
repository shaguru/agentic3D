"""Legacy Python parity and real Rust producer parity through Python/MCP."""

import copy
import json
from pathlib import Path

from jsonschema import Draft7Validator
import pytest

from ezee import (
    PropagationContractError,
    general_boolean_propagation_envelope_contract,
    propagation_envelope_schemas,
)
from ezee.mcp import Server


FIXTURE = Path(__file__).parent / "fixtures" / "propagation_envelope_v1.json"
RUST_FIXTURE = Path(__file__).parent / "fixtures" / "propagation_envelope_rust_v1.json"


class FakeClient:
    def request(self, method: str, params: dict | None = None) -> dict:
        if method == "protocol.describe":
            return {
                "editor": {"shared_document": False},
                "command_schema": {"definitions": {}},
                "command_log_schema": {},
                "obj_import_input_schema": {"type": "object", "properties": {}},
                **{
                    key: {}
                    for key in (
                        "execution_schema",
                        "scene_inspect_schema",
                        "selection_sets_schema",
                        "scene_object_schema",
                        "scene_summary_input_schema",
                        "scene_summary_schema",
                        "scene_snapshot_input_schema",
                        "scene_snapshot_schema",
                        "command_log_replay_schema",
                        "mesh_diagnostics_input_schema",
                        "mesh_diagnostics_output_schema",
                        "render_job_status_schema",
                        "command_log_save_result_schema",
                        "command_log_replay_result_schema",
                        "mesh_edges_schema",
                        "scene_material_schema",
                        "scene_evaluate_schema",
                        "project_assets_schema",
                        "render_metadata_schema",
                        "render_range_schema",
                        "gltf_export_schema",
                        "gltf_import_schema",
                        "obj_import_schema",
                    )
                },
            }
        raise AssertionError(f"unexpected protocol method: {method}")


def fixture() -> dict:
    return json.loads(FIXTURE.read_text(encoding="utf-8"))


def call(server: Server, name: str, arguments: dict) -> dict:
    response = server.handle(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments},
        }
    )
    assert response is not None
    result = response["result"]
    assert result["isError"] is False, result
    return result["structuredContent"]


def test_frozen_fixture_matches_direct_contract_and_schema() -> None:
    value = fixture()
    Draft7Validator(propagation_envelope_schemas()["input"]).validate(value)
    contract = general_boolean_propagation_envelope_contract(value)
    Draft7Validator(propagation_envelope_schemas()["output"]).validate(contract)
    assert contract["status"] == "incomplete"
    assert contract["envelope"] == value
    assert contract["envelope"]["operation"] == "difference"
    assert contract["envelope"]["missing_proofs"] == sorted(
        contract["envelope"]["missing_proofs"]
    )
    assert contract["certified"] is False
    assert contract["publication_available"] is False
    assert contract["mutation_available"] is False
    assert "propagated_error_certified" in contract["unavailable_gates"]


def test_frozen_fixture_matches_mcp_dispatch_byte_for_byte() -> None:
    server = Server(FakeClient())
    tool = next(
        tool for tool in server.tools if tool["name"] == "ezee_boolean_propagation_envelope"
    )
    assert tool["annotations"]["readOnlyHint"] is True
    assert tool["annotations"]["destructiveHint"] is False
    value = fixture()
    direct = general_boolean_propagation_envelope_contract(value)
    mcp = call(server, "ezee_boolean_propagation_envelope", {"envelope": value})
    Draft7Validator(tool["outputSchema"]).validate(mcp)
    assert mcp == direct
    assert mcp["envelope"]["digest"] == value["digest"]
    assert mcp["diagnostic_only"] is True


def rust_fixture(operation: str = "difference") -> dict:
    values = json.loads(RUST_FIXTURE.read_text(encoding="utf-8"))
    assert {value["operation"] for value in values} == {
        "union", "intersection", "difference"
    }
    return next(value for value in values if value["operation"] == operation)


@pytest.mark.parametrize("operation", ["union", "intersection", "difference"])
def test_real_rust_wire_fixture_roundtrips_through_python_and_mcp(operation: str) -> None:
    # This file is generated and checked by Rust's boolean_wire_parity.rs using
    # the production result/output/envelope pipeline, rather than Python data.
    value = rust_fixture(operation)
    Draft7Validator(propagation_envelope_schemas()["input"]).validate(value)
    direct = general_boolean_propagation_envelope_contract(value)
    server = Server(FakeClient())
    tool = next(
        tool for tool in server.tools if tool["name"] == "ezee_boolean_propagation_envelope"
    )
    Draft7Validator(tool["inputSchema"]).validate({"envelope": value})
    mcp = call(server, "ezee_boolean_propagation_envelope", {"envelope": value})
    Draft7Validator(tool["outputSchema"]).validate(mcp)
    assert mcp == direct
    assert direct["envelope"] == value
    assert direct["digest"] == value["digest"]
    assert direct["status"] == "complete_unqualified"
    assert value["complete"] is True and value["missing_proof_reasons"]
    assert set(value["missing_proof_reasons"]) <= set(direct["unavailable_gates"])
    assert direct["certified"] is False
    assert direct["publication_available"] is False
    assert direct["mutation_available"] is False
    assert "aggregate_interval" in direct["envelope"]
    assert "checks" not in direct["envelope"]
    assert "missing_proofs" not in direct["envelope"]


@pytest.mark.parametrize(
    ("field", "value", "error"),
    [
        ("classification_interval", [0.0], "two numbers"),
        ("construction_interval", [0.0, 1.0, 2.0], "two numbers"),
        ("stitching_interval", {"lower": 0, "upper": 1}, "two numbers"),
        ("volume_interval", [2.0, 1.0], "ordered"),
        ("output_interval", [-1.0, 1.0], "non-negative"),
        ("construction_interval", [False, 1.0], "finite number"),
        ("classification_interval", [0.0, float("inf")], "finite number"),
        ("output_interval", [0.0, float("nan")], "finite number"),
        ("aggregate_interval", [0.0, 0.0], "enclose the component sum"),
        ("missing_proof_reasons", ["z", "a"], "sorted"),
        ("missing_proof_reasons", ["a", "a"], "duplicate-free"),
        ("certified", True, "certified must remain false"),
        ("publication_ready", True, "publication_ready must remain false"),
        ("mutation_ready", True, "mutation_ready must remain false"),
        ("version", True, "unsupported"),
        ("digest", "F" * 64, "lowercase hexadecimal"),
        ("digest", "+" + "1" * 63, "lowercase hexadecimal"),
    ],
)
def test_real_rust_wire_rejects_malformed_or_publishable_metadata(
    field: str, value: object, error: str,
) -> None:
    invalid = rust_fixture()
    invalid[field] = value
    with pytest.raises(PropagationContractError, match=error):
        general_boolean_propagation_envelope_contract(invalid)


def test_rust_and_legacy_formats_cannot_be_mixed() -> None:
    for field, value in [("checks", 1), ("missing_proofs", [])]:
        invalid = rust_fixture()
        invalid[field] = value
        with pytest.raises(PropagationContractError, match="unknown fields"):
            general_boolean_propagation_envelope_contract(invalid)
        assert not Draft7Validator(propagation_envelope_schemas()["input"]).is_valid(invalid)


def test_rust_metadata_identity_includes_aggregate_and_retains_source_digest() -> None:
    original = rust_fixture()
    expanded = copy.deepcopy(original)
    expanded["aggregate_interval"][1] *= 2.0
    baseline = general_boolean_propagation_envelope_contract(original)
    changed = general_boolean_propagation_envelope_contract(expanded)
    assert changed["digest"] == baseline["digest"] == original["digest"]
    assert changed["canonical_identity_digest"] != baseline["canonical_identity_digest"]
    assert changed["certified"] is False
