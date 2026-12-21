from jsonschema import Draft7Validator
import pytest

from ezee import (
    PropagationContractError,
    general_boolean_propagation_envelope_contract,
    propagation_envelope_schemas,
)
from ezee.mcp import Server


def envelope(*, complete: bool = False) -> dict:
    intervals = {
        f"{name}_interval": {"lower": 0.0, "upper": 1.0e-6}
        for name in ("classification", "construction", "stitching", "volume", "output")
    }
    return {
        "version": 1,
        "operation": "difference",
        **intervals,
        "checks": 24,
        "missing_proofs": [] if complete else ["exact_predicate_enclosure"],
        "complete": complete,
        "certified": False,
        "publication_ready": False,
        "mutation_ready": False,
        "digest": "b" * 64,
    }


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
                        "execution_schema", "scene_inspect_schema", "selection_sets_schema",
                        "scene_object_schema", "scene_summary_input_schema",
                        "scene_summary_schema", "scene_snapshot_input_schema",
                        "scene_snapshot_schema", "command_log_replay_schema",
                        "mesh_diagnostics_input_schema", "mesh_diagnostics_output_schema",
                        "render_job_status_schema", "command_log_save_result_schema",
                        "command_log_replay_result_schema", "mesh_edges_schema",
                        "scene_material_schema", "scene_evaluate_schema", "project_assets_schema",
                        "render_metadata_schema", "render_range_schema", "gltf_export_schema",
                        "gltf_import_schema", "obj_import_schema",
                    )
                },
            }


def call(server: Server, name: str, arguments: dict | None = None) -> dict:
    response = server.handle({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": name, "arguments": arguments or {}},
    })
    assert response is not None
    result = response["result"]
    assert result["isError"] is False, result
    return result["structuredContent"]


def test_contract_canonicalizes_intervals_and_keeps_certification_closed() -> None:
    value = general_boolean_propagation_envelope_contract(envelope())
    assert value["status"] == "incomplete"
    assert value["diagnostic_only"] is True
    assert value["certified"] is False
    assert value["publication_available"] is False
    assert value["mutation_available"] is False
    assert "propagated_error_certified" in value["unavailable_gates"]
    assert len(value["canonical_identity_digest"]) == 64
    Draft7Validator(propagation_envelope_schemas()["output"]).validate(value)


def test_mcp_propagation_tool_is_read_only_and_schema_valid() -> None:
    server = Server(FakeClient())
    tools = {tool["name"]: tool for tool in server.tools}
    tool = tools["ezee_boolean_propagation_envelope"]
    assert tool["annotations"]["readOnlyHint"] is True
    assert tool["annotations"]["destructiveHint"] is False
    value = call(server, "ezee_boolean_propagation_envelope", {"envelope": envelope(complete=True)})
    Draft7Validator(tool["outputSchema"]).validate(value)
    assert value["status"] == "complete_unqualified"
    assert value["certified"] is False
    assert value["mutation_available"] is False


def test_contract_rejects_bad_interval_ordering_missing_proof_order_and_flags() -> None:
    invalid = envelope()
    invalid["classification_interval"] = {"lower": 2.0, "upper": 1.0}
    with pytest.raises(PropagationContractError, match="ordered"):
        general_boolean_propagation_envelope_contract(invalid)
    invalid = envelope()
    invalid["missing_proofs"] = ["z", "a"]
    with pytest.raises(PropagationContractError, match="sorted"):
        general_boolean_propagation_envelope_contract(invalid)
    invalid = envelope()
    invalid["certified"] = True
    with pytest.raises(PropagationContractError, match="certified"):
        general_boolean_propagation_envelope_contract(invalid)
