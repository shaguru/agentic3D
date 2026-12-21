from jsonschema import Draft7Validator

from ezee.mcp import Server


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
    response = server.handle(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments or {}},
        }
    )
    assert response is not None
    result = response["result"]
    assert result["isError"] is False, result
    return result["structuredContent"]


def test_mcp_agent_parity_tools_are_read_only_and_schema_valid() -> None:
    client = FakeClient()
    server = Server(client)
    tools = {tool["name"]: tool for tool in server.tools}
    for name in (
        "ezee_boolean_modifier_contract",
        "ezee_interaction_dispatch",
        "ezee_agent_parity_schemas",
    ):
        assert tools[name]["annotations"]["readOnlyHint"] is True
        assert tools[name]["annotations"]["destructiveHint"] is False

    modifier = {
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
    contract = call(server, "ezee_boolean_modifier_contract", {"modifier": modifier})
    Draft7Validator(tools["ezee_boolean_modifier_contract"]["outputSchema"]).validate(contract)
    assert contract["status"] == "diagnostic_only"
    assert contract["mutation_available"] is False
    assert "transactional_apply" in contract["unavailable_gates"]

    plan = call(
        server,
        "ezee_interaction_dispatch",
        {"profile": "blender", "intent": "preview", "hotkey": "Ctrl+B"},
    )
    Draft7Validator(tools["ezee_interaction_dispatch"]["outputSchema"]).validate(plan)
    assert plan["command"] == "bevel"
    assert plan["execution_available"] is False
    assert plan["mutation_available"] is False

    schemas = call(server, "ezee_agent_parity_schemas")
    assert set(schemas) == {"general_boolean_modifier", "interaction_dispatch"}

