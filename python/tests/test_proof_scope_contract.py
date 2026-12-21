from jsonschema import Draft7Validator
import pytest

from ezee import (
    PROOF_SCOPE,
    ProofScopeContractError,
    general_boolean_proof_scope_contract,
    proof_scope_schemas,
)
from ezee.mcp import Server


_GATES = [
    "exact_construction_root_enclosure",
    "represented_output_proof",
    "robust_predicate_enclosure",
    "scene_dependency_qualified",
    "transactional_apply",
]


def scope(*, proven: bool = True) -> dict:
    domains = {
        name: {
            "domain": name,
            "proven": proven,
            "checks": 4,
            "notes": [f"{name} bounded exact fixture"],
        }
        for name in ("predicate", "construction_root", "volume", "output")
    }
    return {
        "version": 1,
        "scope": PROOF_SCOPE,
        "domains": domains,
        "open_general_gates": _GATES,
        "digest": "c" * 64,
        "certified": False,
        "publication_ready": False,
        "mutation_ready": False,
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


def test_bounded_scope_is_canonical_but_general_gates_remain_open() -> None:
    value = general_boolean_proof_scope_contract(scope())
    assert value["scope"] == PROOF_SCOPE
    assert value["status"] == "bounded_complete"
    assert value["bounded_proof_complete"] is True
    assert value["certified"] is False
    assert value["publication_available"] is False
    assert value["mutation_available"] is False
    assert "transactional_apply" in value["open_general_gates"]
    assert len(value["canonical_identity_digest"]) == 64
    Draft7Validator(proof_scope_schemas()["output"]).validate(value)


def test_mcp_proof_scope_tool_is_read_only_and_schema_valid() -> None:
    server = Server(FakeClient())
    tool = {entry["name"]: entry for entry in server.tools}["ezee_boolean_proof_scope"]
    assert tool["annotations"]["readOnlyHint"] is True
    assert tool["annotations"]["destructiveHint"] is False
    value = call(server, "ezee_boolean_proof_scope", {"proof_scope": scope(proven=False)})
    Draft7Validator(tool["outputSchema"]).validate(value)
    assert value["status"] == "bounded_incomplete"
    assert value["mutation_available"] is False


def test_scope_rejects_missing_general_gate_and_mutating_flags() -> None:
    invalid = scope()
    invalid["open_general_gates"] = _GATES[:-1]
    with pytest.raises(ProofScopeContractError, match="retain"):
        general_boolean_proof_scope_contract(invalid)
    invalid = scope()
    invalid["publication_ready"] = True
    with pytest.raises(ProofScopeContractError, match="publication_ready"):
        general_boolean_proof_scope_contract(invalid)
