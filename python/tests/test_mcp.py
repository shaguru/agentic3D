import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

from jsonschema import Draft7Validator

from ezee import Client
from ezee.action_contract import ACTION_TOOL_CONTRACT


class MCPIntegrationTests(unittest.TestCase):
    def test_boolean_preview_tool_is_read_only_and_explicitly_unqualified(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        try:
            def request(request_id, method, params=None):
                payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
                if params is not None:
                    payload["params"] = params
                process.stdin.write(json.dumps(payload) + "\n")
                process.stdin.flush()
                return json.loads(process.stdout.readline())

            tools = {
                tool["name"]: tool for tool in request(1, "tools/list")["result"]["tools"]
            }
            tool = tools["ezee_boolean_preview"]
            self.assertFalse(tool["annotations"]["destructiveHint"])
            self.assertTrue(tool["annotations"]["readOnlyHint"])
            self.assertIn("left_object_id", tool["inputSchema"]["required"])
            self.assertEqual(tool["outputSchema"]["properties"]["status"]["const"], "diagnostic_only")
            self.assertFalse(tool["outputSchema"]["properties"]["qualified"]["const"])
            contract_tool = tools["ezee_boolean_contract"]
            self.assertTrue(contract_tool["annotations"]["readOnlyHint"])
            self.assertFalse(contract_tool["annotations"]["destructiveHint"])
            preflight_tool = tools["ezee_boolean_apply_preflight"]
            self.assertTrue(preflight_tool["annotations"]["readOnlyHint"])
            self.assertFalse(preflight_tool["annotations"]["destructiveHint"])
            self.assertEqual(
                preflight_tool["inputSchema"]["properties"]["dry_run"]["const"],
                True,
            )
            contract = request(2, "tools/call", {
                "name": "ezee_boolean_contract", "arguments": {},
            })["result"]["structuredContent"]
            self.assertEqual(contract["status"], "diagnostic_only")
            self.assertEqual(contract["contract_version"], 2)
            self.assertEqual(contract["operations"], ["union", "intersection", "difference"])
            self.assertIn("transactional_apply", contract["required_gates"])
            self.assertEqual(
                contract["dependency_identity"]["kind"],
                "canonical_transitive_closure",
            )
            self.assertIn("candidate_mesh_digest", contract["apply_plan"]["guard_fields"])
            self.assertTrue(contract["capabilities"]["preview"]["available"])
            self.assertFalse(contract["capabilities"]["modifier"]["available"])
            self.assertFalse(contract["capabilities"]["apply"]["available"])
            self.assertTrue(all(value is False for value in contract["effects"].values()))
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_mcp_read_output_schemas_validate_live_payloads(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        try:
            def request(request_id, method, params=None):
                payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
                if params is not None:
                    payload["params"] = params
                process.stdin.write(json.dumps(payload) + "\n")
                process.stdin.flush()
                return json.loads(process.stdout.readline())

            tools = {
                tool["name"]: tool
                for tool in request(1, "tools/list")["result"]["tools"]
            }

            def call(request_id, name, arguments=None):
                result = request(request_id, "tools/call", {
                    "name": name, "arguments": arguments or {},
                })["result"]
                self.assertFalse(result["isError"], result)
                value = result["structuredContent"]
                errors = list(Draft7Validator(tools[name]["outputSchema"]).iter_errors(value))
                self.assertEqual(errors, [], f"{name} output failed schema: {errors}")
                return value

            contract = call(99, "ezee_boolean_contract")
            self.assertEqual(contract["name"], "general_boolean_preview")
            self.assertTrue(contract["read_only"])
            inspect = call(2, "ezee_inspect")
            call(3, "ezee_selection_sets")
            guard = {
                "project_id": inspect["project_id"],
                "expected_revision": inspect["revision"],
                "commands": [{
                    "command": "scene.create_cube",
                    "args": {"name": "Schema cube", "size": 2.0},
                }],
            }
            execution = call(4, "ezee_execute", guard)
            self.assertEqual(execution["results"][0]["result"], "ObjectCreated")
            guard = {"project_id": inspect["project_id"], "expected_revision": execution["revision"]}
            second = call(40, "ezee_execute", {
                **guard,
                "commands": [{
                    "command": "scene.create_cube",
                    "args": {"name": "Boolean preview operand", "size": 1.0},
                }],
            })
            preview = call(41, "ezee_boolean_preview", {
                "left_object_id": 1,
                "right_object_id": 2,
                "operation": "difference",
            })
            self.assertEqual(preview["status"], "diagnostic_only")
            self.assertFalse(preview["qualified"])
            self.assertTrue(preview["stable"])
            preflight = call(42, "ezee_boolean_apply_preflight", {
                "left_object_id": 1,
                "right_object_id": 2,
                "operation": "difference",
                "expected_revision": second["revision"],
                "dry_run": True,
            })
            self.assertEqual(preflight["status"], "unavailable")
            self.assertTrue(preflight["diagnostic_only"])
            self.assertTrue(preflight["dry_run"])
            self.assertFalse(preflight["can_apply"])
            self.assertTrue(preflight["stable"])
            self.assertTrue(all(not gate["satisfied"] for gate in preflight["gates"].values()))
            self.assertIn("mutation_guards", preflight)
            self.assertFalse(preflight["mutation_guards"]["allocator_watermark"]["satisfied"])
            self.assertFalse(preflight["mutation_guards"]["history"]["satisfied"])
            self.assertIn("candidate_guards", preflight)
            self.assertTrue(all(
                not guard["satisfied"] for guard in preflight["candidate_guards"].values()
            ))
            self.assertTrue(all(value is False for value in preflight["effects"].values()))
            guard["expected_revision"] = second["revision"]
            call(5, "ezee_object", {"object_id": 1})
            call(6, "ezee_edges", {"object_id": 1})
            call(7, "ezee_evaluate", {"object_id": 1})
            call(8, "ezee_assets")
            selected = call(9, "ezee_execute", {
                **guard, "commands": [{"command": "selection.modify_components", "args": {
                    "object_id": 1, "mode": "edge", "operation": "ring",
                    "seeds": {"edges": [{"from": 1, "to": 2}]},
                }}],
            })
            self.assertEqual(selected["results"][0]["result"], "Changed")
            self.assertEqual(len(call(10, "ezee_inspect")["selection"]["edges"]), 4)
            state = call(11, "ezee_inspect")
            guard = {"project_id": state["project_id"], "expected_revision": state["revision"]}
            deleted = call(12, "ezee_execute", {**guard, "commands": [{
                "command": "mesh.delete_faces", "args": {"object_id": 1, "face_ids": [10]},
            }]})
            guard["expected_revision"] = deleted["revision"]
            edges = [e["edge"] for e in call(13, "ezee_edges", {"object_id": 1})["edges"] if len(e["faces"]) == 1]
            fill = {"command": "mesh.fill_holes", "args": {"object_id": 1, "edges": edges}}
            dry = call(14, "ezee_execute", {**guard, "commands": [fill], "dry_run": True})
            filled = call(15, "ezee_execute", {**guard, "commands": [fill]})
            self.assertEqual(dry["results"], filled["results"])
            guard["expected_revision"] = filled["revision"]
            cap = filled["results"][0]["data"]["change"]["created_faces"]
            triangles = call(16, "ezee_execute", {**guard, "commands": [{
                "command": "mesh.triangulate_faces", "args": {"object_id": 1, "face_ids": cap},
            }]})
            self.assertEqual(len(triangles["results"][0]["data"]["change"]["created_faces"]), 2)
            self.assertEqual(call(17, "ezee_evaluate", {"object_id": 1})["stats"]["boundary_edges"], 0)
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_native_action_registry_is_discoverable(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        try:
            def request(request_id, method, params=None):
                payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
                if params is not None:
                    payload["params"] = params
                process.stdin.write(json.dumps(payload) + "\n")
                process.stdin.flush()
                return json.loads(process.stdout.readline())

            tools = request(1, "tools/list")["result"]["tools"]
            self.assertTrue(any(tool["name"] == "ezee_actions" for tool in tools))
            action_tool = next(tool for tool in tools if tool["name"] == "ezee_action")
            self.assertEqual(action_tool["name"], ACTION_TOOL_CONTRACT["name"])
            self.assertEqual(
                action_tool["inputSchema"]["properties"]["name"]["enum"],
                ACTION_TOOL_CONTRACT["inputSchema"]["properties"]["name"]["enum"],
            )
            self.assertEqual(
                action_tool["inputSchema"]["required"],
                ["name", "project_id", "expected_revision"],
            )
            result = request(2, "tools/call", {
                "name": "ezee_actions", "arguments": {"name": "ui.loop_cut"}
            })
            actions = result["result"]["structuredContent"]["actions"]
            self.assertEqual(len(actions), 1)
            self.assertEqual(actions[0]["name"], "ui.loop_cut")
            result = request(3, "tools/call", {
                "name": "ezee_action", "arguments": {
                    "name": "ui.frame_all", "project_id": "00000000-0000-0000-0000-000000000000",
                    "expected_revision": 0,
                }
            })
            self.assertTrue(result["result"]["isError"])
            self.assertEqual(result["result"]["structuredContent"]["error"]["code"], "bridge_required")
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_combined_registry_is_discoverable(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        try:
            def request(request_id, method, params=None):
                payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
                if params is not None:
                    payload["params"] = params
                process.stdin.write(json.dumps(payload) + "\n")
                process.stdin.flush()
                return json.loads(process.stdout.readline())

            tools = request(1, "tools/list")["result"]["tools"]
            self.assertTrue(any(tool["name"] == "ezee_registry" for tool in tools))
            execute_tool = next(tool for tool in tools if tool["name"] == "ezee_execute")
            self.assertIn("outputSchema", execute_tool)
            self.assertEqual(execute_tool["outputSchema"]["title"], "Execution")
            render_tool = next(tool for tool in tools if tool["name"] == "ezee_render_job")
            self.assertIn("outputSchema", render_tool)
            for name in (
                "ezee_inspect", "ezee_selection_sets", "ezee_object", "ezee_edges",
                "ezee_material", "ezee_evaluate", "ezee_assets", "ezee_render",
                "ezee_render_range", "ezee_export_gltf", "ezee_import_gltf",
                "ezee_import_obj", "ezee_command_log_save", "ezee_command_log_replay",
            ):
                self.assertIn("outputSchema", next(tool for tool in tools if tool["name"] == name))
            result = request(2, "tools/call", {
                "name": "ezee_registry", "arguments": {"name": "mesh.extrude"}
            })
            entry = result["result"]["structuredContent"]["entries"][0]
            self.assertEqual(entry["kind"], "scene_command")
            self.assertIn("input_schema", entry)
            result = request(3, "tools/call", {
                "name": "ezee_registry", "arguments": {}
            })
            self.assertEqual(
                result["result"]["structuredContent"]["counts"],
                {"commands": 121, "actions": 59, "entries": 180},
            )
        finally:
            process.terminate()
            process.wait(timeout=5)
            process.stdin.close()
            process.stdout.close()

    def test_named_selection_sets_are_discoverable_and_recalled(self):
        from ezee import Client
        import tempfile

        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        with tempfile.TemporaryDirectory() as folder:
            project = Path(folder) / "sets.ezee"
            with Client(binary) as app:
                cube = app.create_cube("MCP selection sets")
                app.select_vertices(cube, [1, 2])
                app.save_selection_set("top-pair")
                app.save(project)
                inspect = app.inspect()
            guard = {"project_id": inspect["project_id"], "expected_revision": inspect["revision"]}
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_selection_sets", "arguments": {}}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_execute", "arguments": {**guard, "commands": [
                        {"command": "scene.clear_selection"},
                        {"command": "selection.apply_set", "args": {"name": "top-pair"}},
                    ]}}},
                {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
            ]
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", binary, "--project", str(project)],
                input="".join(json.dumps(request) + "\n" for request in requests),
                text=True, capture_output=True, timeout=30, check=True,
            )
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            tools = responses[1]["result"]["tools"]
            self.assertTrue(any(tool["name"] == "ezee_selection_sets" for tool in tools))
            self.assertEqual(
                responses[2]["result"]["structuredContent"]["sets"]["top-pair"]["vertices"],
                [1, 2],
            )
            self.assertFalse(responses[3]["result"]["isError"])
            self.assertEqual(responses[4]["result"]["structuredContent"]["selection"]["vertices"], [1, 2])

    def test_component_delete_and_selected_bevel_execute_and_reopen(self):
        from ezee import Client
        import tempfile

        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        with tempfile.TemporaryDirectory() as folder:
            project = Path(folder) / "source.ezee"
            saved = Path(folder) / "deleted.ezee"
            with Client(binary) as app:
                for name in ["Vertex delete", "Edge delete", "Face delete", "Selected bevel", "Vertex bevel", "Connected bevel"]:
                    app.create_cube(name)
                app.save(project)
                original = app.inspect()
            guard = {"project_id": original["project_id"], "expected_revision": original["revision"]}
            commands = [
                {"command": "mesh.select_vertices", "args": {"object_id": 1, "vertex_ids": [1]}},
                {"command": "mesh.delete_vertices", "args": {"object_id": 1, "vertex_ids": [1]}},
                {"command": "mesh.delete_edges", "args": {"object_id": 2, "edges": [{"from": 1, "to": 2}]}},
                {"command": "mesh.delete_faces", "args": {"object_id": 3, "face_ids": [10]}},
                {"command": "mesh.bevel_edges", "args": {"object_id": 4, "edges": [{"from": 1, "to": 2}], "width": 0.2, "segments": 1, "profile": 0.5}},
                {"command": "mesh.bevel_vertices", "args": {"object_id": 5, "vertex_ids": [1], "width": 0.2, "segments": 1, "profile": 0.5}},
                {"command": "mesh.bevel_edges", "args": {"object_id": 6, "edges": [{"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}], "width": 0.2, "segments": 1, "profile": 0.5}},
            ]
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "ezee_execute", "arguments": {
                    **guard, "commands": commands,
                }}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "ezee_inspect"}},
                {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "ezee_execute", "arguments": {
                    **guard, "commands": commands,
                }}},
                {"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "ezee_save", "arguments": {
                    **guard, "expected_revision": guard["expected_revision"] + 1, "path": str(saved),
                }}},
            ]
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", binary, "--project", str(project)],
                input="".join(json.dumps(request) + "\n" for request in requests),
                text=True, capture_output=True, timeout=30, check=True,
            )
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            execute = next(tool for tool in responses[1]["result"]["tools"] if tool["name"] == "ezee_execute")
            for command in commands:
                self.assertIn(command["command"], json.dumps(execute["inputSchema"]))
            edited = responses[2]["result"]
            self.assertFalse(edited["isError"])
            self.assertEqual(edited["structuredContent"]["results"][1]["data"]["change"]["removed_vertices"], [1])
            scene = responses[3]["result"]["structuredContent"]
            self.assertEqual([obj["mesh"]["faces"] for obj in scene["objects"]], [3, 4, 5, 7, 7, 10])
            bevel_change = edited["structuredContent"]["results"][4]["data"]["change"]
            self.assertEqual(len(bevel_change["created_vertices"]), 4)
            vertex_change = edited["structuredContent"]["results"][5]["data"]["change"]
            self.assertEqual(len(vertex_change["created_vertices"]), 3)
            connected_change = edited["structuredContent"]["results"][6]["data"]["change"]
            self.assertEqual(len(connected_change["selected_faces"]), 4)
            self.assertEqual(responses[4]["result"]["structuredContent"]["error"]["code"], "revision_conflict")
            self.assertFalse(responses[5]["result"]["isError"])
            with Client(binary, project=saved) as reopened:
                self.assertEqual(reopened.inspect()["digest"], scene["digest"])

    def test_initialize_discover_model_and_reject_stale_write(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )
        self.addCleanup(process.stdout.close)
        def request(request_id, method, params=None):
            payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                payload["params"] = params
            process.stdin.write(json.dumps(payload) + "\n")
            process.stdin.flush()
            response = json.loads(process.stdout.readline())
            self.assertEqual(response["id"], request_id)
            return response["result"]
        try:
            initialized = request(1, "initialize", {"protocolVersion": "2025-06-18",
                                                   "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}})
            self.assertEqual(initialized["protocolVersion"], "2025-06-18")
            process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            process.stdin.flush()
            tools = request(2, "tools/list")["tools"]
            compatibility_tool = next(t for t in tools if t["name"] == "ezee_compatibility")
            self.assertTrue(compatibility_tool["annotations"]["readOnlyHint"])
            compatibility = request(2.25, "tools/call", {
                "name": "ezee_compatibility", "arguments": {}
            })["structuredContent"]
            self.assertEqual(compatibility["command_registry"]["version"], 1)
            self.assertGreaterEqual(compatibility["project"]["current_schema_version"], 1)
            execute = next(t for t in tools if t["name"] == "ezee_execute")
            commands_tool = next(t for t in tools if t["name"] == "ezee_commands")
            self.assertIn("include_schemas", commands_tool["inputSchema"]["properties"])
            registry = request(2.5, "tools/call", {
                "name": "ezee_commands", "arguments": {"name": "mesh.extrude"}
            })["structuredContent"]
            self.assertEqual(registry["commands"][0]["name"], "mesh.extrude")
            self.assertIn("output_schema", registry["commands"][0])
            self.assertIn("Transform", execute["inputSchema"]["definitions"])
            self.assertIn("expected_revision", execute["inputSchema"]["required"])
            scene = request(3, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            result = request(4, "tools/call", {
                "name": "ezee_execute", "arguments": {**guard, "commands": [
                    {"command": "scene.create_cube", "args": {"name": "MCP cube", "size": 2.0}}]}
            })
            self.assertFalse(result["isError"])
            scene = request(5, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            self.assertEqual(scene["object_count"], 1)
            self.assertEqual(scene["objects"][0]["name"], "MCP cube")
            stale = request(6, "tools/call", {
                "name": "ezee_execute", "arguments": {**guard, "commands": [
                    {"command": "scene.delete", "args": {"object_id": 1}}]}
            })
            self.assertTrue(stale["isError"])
            self.assertEqual(stale["structuredContent"]["error"]["code"], "revision_conflict")
            inventory = request(7, "tools/call", {
                "name": "ezee_edges", "arguments": {"object_id": 1}
            })["structuredContent"]["edges"]
            self.assertEqual(len(inventory), 12)
            self.assertIn("EdgeRef", execute["inputSchema"]["definitions"])
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            commands = [{"command": "mesh.loop_cut", "args": {
                "object_id": 1, "edge": inventory[0]["edge"], "position": .25,
            }}]
            preview = request(8, "tools/call", {
                "name": "ezee_execute", "arguments": {**guard, "commands": commands, "dry_run": True}
            })
            self.assertFalse(preview["isError"])
            self.assertEqual(request(9, "tools/call", {"name": "ezee_inspect"})["structuredContent"], scene)
            cut = request(10, "tools/call", {
                "name": "ezee_execute", "arguments": {**guard, "commands": commands}
            })
            self.assertFalse(cut["isError"])
            change = cut["structuredContent"]["results"][0]["data"]["change"]
            self.assertEqual(len(change["selected_edges"]), 4)
            self.assertEqual(len(change["face_remap"]), 4)
            edited = request(11, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            self.assertEqual(edited["objects"][0]["mesh"]["faces"], 10)
            self.assertEqual(edited["selection"]["edges"], change["selected_edges"])
            guard = {"project_id": edited["project_id"], "expected_revision": edited["revision"]}
            animation = request(12, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [
                    {"command": "animation.set_transform_keyframe", "args": {
                        "object_id": 1, "keyframe": {"frame": 0.0, "transform": {
                            "translation": [0.0, 0.0, 0.0],
                            "rotation_degrees": [0.0, 0.0, 0.0],
                            "scale": [1.0, 1.0, 1.0]}}}},
                    {"command": "animation.set_transform_keyframe", "args": {
                        "object_id": 1, "keyframe": {"frame": 10.0, "transform": {
                            "translation": [2.0, 0.0, 0.0],
                            "rotation_degrees": [0.0, 0.0, 0.0],
                            "scale": [1.0, 1.0, 1.0]}}}},
                    {"command": "animation.set_frame", "args": {"frame": 5.0}},
                ]
            }})
            self.assertFalse(animation["isError"])
            evaluated = request(13, "tools/call", {"name": "ezee_evaluate", "arguments": {
                "object_id": 1, "frame": 5.0
            }})
            self.assertFalse(evaluated["isError"])
            self.assertEqual(evaluated["structuredContent"]["frame"], 5.0)
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                self.fail("MCP server did not exit on EOF")

    def test_modifier_execute_evaluate_and_apply_tools(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )
        self.addCleanup(process.stdout.close)

        def request(request_id, method, params=None):
            payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                payload["params"] = params
            process.stdin.write(json.dumps(payload) + "\n")
            process.stdin.flush()
            response = json.loads(process.stdout.readline())
            self.assertEqual(response["id"], request_id)
            return response["result"]

        try:
            request(1, "initialize", {"protocolVersion": "2025-06-18",
                                       "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}})
            process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            process.stdin.flush()
            scene = request(2, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            create = request(3, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "scene.create_cube", "args": {"name": "Modifier cube", "size": 2.0}}]
            }})
            self.assertFalse(create["isError"])
            scene = request(4, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            added = request(5, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.add_bevel", "args": {
                    "object_id": 1, "name": "Rounded", "width": 0.2, "segments": 6, "profile": 0.65
                }}]
            }})
            self.assertFalse(added["isError"])
            scene = request(6, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            evaluated = request(7, "tools/call", {"name": "ezee_evaluate", "arguments": {
                "object_id": 1, "target": "viewport"
            }})
            self.assertFalse(evaluated["isError"])
            self.assertGreater(evaluated["structuredContent"]["stats"]["vertices"], 24)
            modifier = request(8, "tools/call", {"name": "ezee_object", "arguments": {"object_id": 1}})["structuredContent"]["modifiers"][0]
            modifier["data"]["show_viewport"] = False
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            changed = request(9, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.set", "args": {"object_id": 1, "modifier": modifier}}]
            }})
            self.assertFalse(changed["isError"])
            self.assertEqual(request(10, "tools/call", {"name": "ezee_evaluate", "arguments": {"object_id": 1}})["structuredContent"]["stats"]["vertices"], 8)
            scene = request(11, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            applied = request(12, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.apply", "args": {"object_id": 1, "modifier_id": 1, "target": "render"}}]
            }})
            self.assertFalse(applied["isError"])
            applied_vertices = applied["structuredContent"]["results"][0]["data"]["mesh"]["vertices"]
            self.assertEqual(applied_vertices, evaluated["structuredContent"]["stats"]["vertices"])
            scene = request(13, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            array = request(14, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.add_array", "args": {
                    "object_id": 1, "name": "Array", "count": 2,
                    "offset": [3.0, 0.0, 0.0],
                    "object_offset": {"translation": [0.0, 0.0, 0.0],
                                      "rotation_degrees": [0.0, 0.0, 0.0],
                                      "scale": [1.0, 1.0, 1.0]},
                }}]
            }})
            self.assertFalse(array["isError"])
            repeated = request(15, "tools/call", {"name": "ezee_evaluate", "arguments": {"object_id": 1}})
            self.assertFalse(repeated["isError"])
            self.assertEqual(repeated["structuredContent"]["stats"]["vertices"], applied_vertices * 2)
            scene = request(16, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            solidified = request(17, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.add_solidify", "args": {
                    "object_id": 1, "name": "Solidify", "thickness": 0.1, "offset": 0.0,
                }}]
            }})
            self.assertFalse(solidified["isError"])
            closed = request(18, "tools/call", {"name": "ezee_evaluate", "arguments": {"object_id": 1}})
            self.assertFalse(closed["isError"])
            self.assertEqual(closed["structuredContent"]["stats"]["boundary_edges"], 0)
            scene = request(19, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            subdivided = request(20, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.add_subdivision", "args": {
                    "object_id": 1, "name": "Subdivision", "levels": 1, "render_levels": 1,
                }}]
            }})
            self.assertFalse(subdivided["isError"])
            smooth = request(21, "tools/call", {"name": "ezee_evaluate", "arguments": {"object_id": 1}})
            self.assertFalse(smooth["isError"])
            self.assertGreater(smooth["structuredContent"]["stats"]["faces"], closed["structuredContent"]["stats"]["faces"])
            scene = request(22, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            weighted = request(23, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "modifier.add_weighted_normal", "args": {
                    "object_id": 1, "name": "Weighted Normal", "strength": 1.0,
                }}]
            }})
            self.assertFalse(weighted["isError"])
            shaded = request(24, "tools/call", {"name": "ezee_evaluate", "arguments": {"object_id": 1}})
            self.assertFalse(shaded["isError"])
            self.assertTrue(shaded["structuredContent"]["mesh"]["corner_normals"])
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                self.fail("MCP server did not exit on EOF")

    def test_material_read_and_transactional_edit_tool(self):
        binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))
        process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", binary],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )
        self.addCleanup(process.stdout.close)

        def request(request_id, method, params=None):
            payload = {"jsonrpc": "2.0", "id": request_id, "method": method}
            if params is not None:
                payload["params"] = params
            process.stdin.write(json.dumps(payload) + "\n")
            process.stdin.flush()
            response = json.loads(process.stdout.readline())
            self.assertEqual(response["id"], request_id)
            return response["result"]

        try:
            request(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}})
            process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            process.stdin.flush()
            tools = request(2, "tools/list")["tools"]
            self.assertIn("ezee_material", {tool["name"] for tool in tools})
            scene = request(3, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            request(4, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "scene.create_cube", "args": {"name": "Material cube", "size": 2.0}},
                    {"command": "material.create", "args": {"material": {"name": "Paint", "base_color": [0.1, 0.2, 0.3, 1.0], "metallic": 0.2, "roughness": 0.4}}},
                    {"command": "material.assign", "args": {"object_id": 1, "material": "Paint"}}]
            }})
            material = request(5, "tools/call", {"name": "ezee_material", "arguments": {"name": "Paint"}})
            self.assertFalse(material["isError"])
            self.assertEqual(material["structuredContent"]["object_ids"], [1])
            scene = request(6, "tools/call", {"name": "ezee_inspect"})["structuredContent"]
            guard = {"project_id": scene["project_id"], "expected_revision": scene["revision"]}
            edited = material["structuredContent"]["material"]
            edited["name"] = "Paint Updated"
            edited["emission_color"] = [0.1, 0.2, 0.3]
            edited["emission_strength"] = 2.0
            changed = request(7, "tools/call", {"name": "ezee_execute", "arguments": {
                **guard, "commands": [{"command": "material.set", "args": {"name": "Paint", "material": edited}}]
            }})
            self.assertFalse(changed["isError"])
            self.assertEqual(request(8, "tools/call", {"name": "ezee_object", "arguments": {"object_id": 1}})["structuredContent"]["material"], "Paint Updated")
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                self.fail("MCP server did not exit on EOF")

