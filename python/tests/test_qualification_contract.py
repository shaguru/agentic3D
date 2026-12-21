from jsonschema import Draft7Validator
import pytest

from ezee import (
    QualificationContractError,
    general_boolean_qualification_evidence_contract,
    qualification_evidence_schemas,
)
from ezee.mcp import Server


def matrix(*, qualified: bool = False) -> dict:
    domains = {
        name: {
            "domain": name,
            "complete": True,
            "qualified": qualified,
            "checks": 4,
            "failures": [] if qualified else [f"{name} gate remains open"],
        }
        for name in ("predicate", "construction", "contact", "output")
    }
    return {
        "version": 1,
        **domains,
        "all_complete": True,
        "all_qualified": qualified,
        "publication_ready": False,
        "mutation_ready": False,
        "digest": "a" * 64,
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


def test_contract_canonicalizes_four_domains_and_keeps_mutation_closed() -> None:
    value = general_boolean_qualification_evidence_contract(matrix())
    assert value["status"] == "complete_unqualified"
    assert value["diagnostic_only"] is True
    assert value["publication_available"] is False
    assert value["mutation_available"] is False
    assert "predicate_qualified" in value["unavailable_gates"]
    assert len(value["canonical_identity_digest"]) == 64
    Draft7Validator(qualification_evidence_schemas()["output"]).validate(value)


def test_mcp_qualification_tool_is_read_only_and_schema_valid() -> None:
    server = Server(FakeClient())
    tools = {tool["name"]: tool for tool in server.tools}
    tool = tools["ezee_boolean_qualification_evidence"]
    assert tool["annotations"]["readOnlyHint"] is True
    assert tool["annotations"]["destructiveHint"] is False
    value = call(server, "ezee_boolean_qualification_evidence", {"evidence": matrix(qualified=True)})
    Draft7Validator(tool["outputSchema"]).validate(value)
    assert value["status"] == "qualified"
    assert value["publication_available"] is False
    assert value["mutation_available"] is False


def test_contract_rejects_inconsistent_or_mutating_evidence() -> None:
    invalid = matrix()
    invalid["all_qualified"] = True
    with pytest.raises(QualificationContractError, match="all_qualified"):
        general_boolean_qualification_evidence_contract(invalid)
    invalid = matrix()
    invalid["publication_ready"] = True
    with pytest.raises(QualificationContractError, match="publication_ready"):
        general_boolean_qualification_evidence_contract(invalid)
