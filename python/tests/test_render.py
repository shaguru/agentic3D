import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

from ezee import Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))


def small_settings():
    return {"camera": {"position": [4, -5, 3], "target": [0, 0, 0], "up": [0, 0, 1], "fov_degrees": 50},
            "lights": [{"name": "Key", "position": [3, -4, 6], "color": [1, .9, .8], "intensity": 80}],
            "environment": [.02, .03, .05], "width": 48, "height": 32, "samples": 1, "max_bounces": 1, "seed": 17}


class RenderIntegrationTests(unittest.TestCase):
    def test_sdk_and_json_rpc_export_self_contained_gltf(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "scene.ezee"
            output = root / "scene.gltf"
            with Client(BINARY) as app:
                app.create_cube("glTF cube")
                app.save(project)
                report = app.export_gltf(output)
                self.assertEqual(report["object_count"], 1)
                self.assertEqual(report["mesh_count"], 1)
                self.assertTrue(output.is_file())
                document = json.loads(output.read_text(encoding="utf-8"))
                self.assertEqual(document["asset"]["version"], "2.0")
                self.assertTrue(document["buffers"][0]["uri"].startswith(
                    "data:application/octet-stream;base64,"))
            with Client(BINARY, project=project) as reopened:
                rpc_output = root / "rpc.gltf"
                result = reopened.request("project.export_gltf", {"path": str(rpc_output)})
                self.assertEqual(result["mesh_count"], 1)
                self.assertTrue(rpc_output.is_file())

    def test_sdk_imports_exported_gltf_into_a_new_document(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            interchange = root / "source.gltf"
            with Client(BINARY) as app:
                obj = app.create_cube("Import cube")
                app.create_material({"name": "Import paint", "base_color": [0.2, 0.4, 0.8, 1.0],
                                     "metallic": 0.3, "roughness": 0.25})
                app.assign_material(obj, "Import paint")
                app.set_transform_keyframe(obj, 24.0, {
                    "translation": [1.0, 2.0, 3.0],
                    "rotation_degrees": [0.0, 30.0, 0.0],
                    "scale": [1.1, 1.1, 1.1],
                }, interpolation="step")
                app.save(source)
                app.export_gltf(interchange)
            with Client(BINARY) as imported:
                report = imported.import_gltf(interchange)
                self.assertEqual(report["report"]["object_count"], 1)
                self.assertEqual(report["report"]["material_count"], 1)
                self.assertEqual(len(imported.object(1)["mesh"]["faces"]), 12)
                self.assertEqual(len(imported.object(1)["transform_keyframes"]), 1)
                self.assertEqual(imported.object(1)["material"], "Import paint")
                self.assertEqual(imported.inspect()["revision"], report["revision"])
                digest = imported.inspect()["digest"]
                journal = imported.command_log()
                self.assertEqual(journal["entries"][0]["operation"]["commands"][0]["command"],
                                 "scene.import_data")
                imported.undo()
                self.assertEqual(imported.inspect()["objects"], [])
                imported.redo()
                self.assertEqual(imported.inspect()["digest"], digest)
            interchange.unlink()
            journal_path = root / "journal.json"
            replay_path = root / "replayed.ezee"
            journal_path.write_text(json.dumps(journal), encoding="utf-8")
            subprocess.run([BINARY, "replay", str(journal_path), str(replay_path)],
                           capture_output=True, text=True, check=True, timeout=30)
            with Client(BINARY, project=replay_path) as replayed:
                self.assertEqual(replayed.inspect()["digest"], digest)

    def test_invalid_gltf_accessor_leaves_existing_document_unchanged(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "invalid.gltf"
            with Client(BINARY) as app:
                app.create_cube("Preserved")
                app.export_gltf(path)
                document = json.loads(path.read_text(encoding="utf-8"))
                position = document["meshes"][0]["primitives"][0]["attributes"]["POSITION"]
                document["accessors"][position]["byteOffset"] = 10000000
                path.write_text(json.dumps(document), encoding="utf-8")
                before = app.inspect()
                journal = app.command_log()
                with self.assertRaises(EzeeError):
                    app.import_gltf(path)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)

    def test_mcp_discovers_and_runs_gltf_import_tool(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            interchange = root / "source.gltf"
            target = root / "target.ezee"
            with Client(BINARY) as app:
                app.create_cube("MCP import")
                app.save(source)
                app.export_gltf(interchange)
            with Client(BINARY) as app:
                app.save(target)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_import_gltf", "arguments": {"path": str(interchange)}}},
            ]
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY, "--project", str(target)],
                input="".join(json.dumps(r) + "\n" for r in requests),
                text=True, capture_output=True, timeout=30, check=True,
            )
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            tools = {tool["name"]: tool for tool in responses[1]["result"]["tools"]}
            self.assertIn("ezee_import_gltf", tools)
            self.assertFalse(responses[2]["result"]["isError"])
            self.assertEqual(responses[2]["result"]["structuredContent"]["report"]["object_count"], 1)

    def test_mcp_discovers_and_runs_gltf_export_tool(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "scene.ezee"
            output = root / "mcp.gltf"
            with Client(BINARY) as app:
                app.create_cube("MCP glTF")
                app.save(project)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_export_gltf", "arguments": {"path": str(output)}}},
            ]
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY, "--project", str(project)],
                input="".join(json.dumps(r) + "\n" for r in requests),
                text=True, capture_output=True, timeout=30, check=True,
            )
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            tools = {tool["name"]: tool for tool in responses[1]["result"]["tools"]}
            self.assertIn("ezee_export_gltf", tools)
            self.assertFalse(tools["ezee_export_gltf"]["annotations"]["readOnlyHint"])
            self.assertFalse(responses[2]["result"]["isError"])
            self.assertTrue(output.is_file())
            self.assertEqual(responses[2]["result"]["structuredContent"]["mesh_count"], 1)

    def test_sdk_persists_settings_renders_deterministic_png_and_refuses_overwrite(self):
        with tempfile.TemporaryDirectory() as folder:
            project = Path(folder) / "scene.ezee"
            output = Path(folder) / "render.png"
            with Client(BINARY) as app:
                obj = app.create_cube("Render cube")
                app.set_render_settings(small_settings())
                app.save(project)
                first = app.render(output)
                self.assertEqual(first["width"], 48)
                self.assertEqual(first["height"], 32)
                self.assertEqual(first["triangles"], 12)
                digest = first["digest"]
                with self.assertRaises(EzeeError) as error:
                    app.render(output)
                self.assertEqual(error.exception.code, "io_error")
                second = app.render(output, overwrite=True)
                self.assertEqual(second["digest"], digest)
                self.assertEqual(app.inspect()["render_settings"]["seed"], 17)
            with Client(BINARY, project=project) as reopened:
                self.assertEqual(reopened.inspect()["render_settings"]["width"], 48)
                self.assertEqual(reopened.render(Path(folder) / "again.png")["digest"], digest)

    def test_frame_range_render_writes_numbered_pngs(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder) / "frames"
            with Client(BINARY) as app:
                app.create_cube("Range")
                result = app.render_range(output, start=0.0, end=2.0, step=1.0,
                                          settings=small_settings())
                self.assertEqual(len(result["frames"]), 3)
                self.assertEqual(result["frames"][1]["frame"], 1.0)
                self.assertTrue((output / "frame_000000.png").exists())
                self.assertTrue((output / "frame_000002.png").exists())

    def test_mcp_discovers_render_tool_and_returns_artifact_metadata(self):
        with tempfile.TemporaryDirectory() as folder:
            project = Path(folder) / "scene.ezee"
            output = Path(folder) / "mcp.png"
            with Client(BINARY) as app:
                app.create_cube("MCP render")
                app.set_render_settings(small_settings())
                app.save(project)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "ezee_render", "arguments": {"path": str(output)}}},
            ]
            result = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY, "--project", str(project)],
                input="".join(json.dumps(r) + "\n" for r in requests), text=True, capture_output=True, timeout=30, check=True)
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            self.assertEqual([r["id"] for r in responses], [1, 2, 3])
            tools = {t["name"]: t for t in responses[1]["result"]["tools"]}
            self.assertFalse(tools["ezee_render"]["annotations"]["readOnlyHint"])
            self.assertIn("ezee_render_range", tools)
            self.assertIn("ezee_render_start", tools)
            self.assertIn("ezee_render_range_start", tools)
            self.assertTrue(tools["ezee_render_job"]["annotations"]["readOnlyHint"])
            self.assertIn("ezee_render_cancel", tools)
            self.assertFalse(responses[2]["result"]["isError"])
            self.assertTrue(output.is_file())
            self.assertEqual(responses[2]["result"]["structuredContent"]["width"], 48)

    def test_async_render_jobs_report_progress_and_cancel(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            with Client(BINARY) as app:
                app.create_cube("Async render")
                started = app.render_start(root / "async.png", settings=small_settings())
                self.assertEqual((started["state"], started["completed_rows"], started["progress"]),
                                 ("queued", 0, 0.0))
                self.assertEqual((started["width"], started["total_rows"], started["samples"]), (48, 32, 1))
                self.assertEqual(started["camera"]["position"], small_settings()["camera"]["position"])
                completed = app.wait_render(started["job_id"], timeout=10)
                self.assertEqual(completed["state"], "completed")
                self.assertEqual(completed["progress"], 1.0)
                self.assertEqual(completed["result"]["renderer"], "ezee-cpu-path-tracer")
                self.assertTrue((root / "async.png").is_file())

                range_started = app.render_range_start(
                    root / "frames", start=0.0, end=2.0,
                    settings={**small_settings(), "width": 16, "height": 12})
                range_done = app.wait_render(range_started["job_id"], timeout=10)
                self.assertEqual(range_done["state"], "completed")
                self.assertEqual(range_done["completed_frames"], 3)
                self.assertEqual(len(range_done["result"]["frames"]), 3)
                self.assertTrue((root / "frames" / "frame_000002.png").is_file())

                cancel_started = app.render_start(
                    root / "cancel.png",
                    settings={"width": 1024, "height": 1024, "samples": 1,
                              "max_bounces": 0})
                app.cancel_render(cancel_started["job_id"])
                cancelled = app.wait_render(cancel_started["job_id"], timeout=10)
                self.assertEqual(cancelled["state"], "cancelled")
                self.assertEqual(cancelled["error"]["code"], "render_cancelled")
                self.assertFalse((root / "cancel.png").exists())

    def test_render_progress_subscription_delivers_json_rpc_notifications(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            output = root / "subscribed.png"
            with Client(BINARY) as app:
                subscription = app.render_subscribe()
                self.assertTrue(subscription["subscribed"])
                started = app.render_start(
                    output,
                    settings={"width": 128, "height": 128, "samples": 1,
                              "max_bounces": 0},
                )
                events = []
                deadline = time.monotonic() + 10
                status = started
                while status["state"] not in {"completed", "failed", "cancelled"}:
                    events.extend(app.poll_events())
                    status = app.render_job(started["job_id"])
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(0.01)
                def terminal_notification():
                    return any(
                        event.get("method") == "render.job.progress"
                        and event["params"]["status"]["job_id"] == started["job_id"]
                        and event["params"]["status"]["state"] in {"completed", "failed", "cancelled"}
                        for event in events
                    )
                while not terminal_notification() and time.monotonic() < deadline:
                    events.extend(app.poll_events())
                    time.sleep(0.01)
                self.assertTrue(output.is_file())
                matching = [
                    event["params"]["status"] for event in events
                    if event.get("method") == "render.job.progress"
                    and event["params"]["status"]["job_id"] == started["job_id"]
                ]
                self.assertTrue(matching)
                for event_status in matching:
                    for field in ("camera", "samples", "width", "total_rows"):
                        self.assertEqual(event_status[field], started[field])
                self.assertEqual(matching[-1]["state"], "completed")
                self.assertEqual(matching[-1]["progress"], 1.0)
                self.assertFalse(app.render_unsubscribe()["subscribed"])

    def test_json_rpc_and_mcp_render_frame_range(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "scene.ezee"
            rpc_dir = root / "rpc-frames"
            mcp_dir = root / "mcp-frames"
            with Client(BINARY) as app:
                app.create_cube("Range RPC")
                app.set_render_settings(small_settings())
                app.set_animation_settings({"frame_start": 0, "frame_end": 2, "frame_rate": 24})
                app.save(project)
                rpc = app.request("project.render_range", {
                    "output_dir": str(rpc_dir), "start": 0, "end": 2, "step": 1,
                })
                self.assertEqual(len(rpc["frames"]), 3)
                self.assertEqual(rpc["frames"][0]["frame"], 0.0)
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_render_range",
                    "arguments": {"output_dir": str(mcp_dir), "start": 0, "end": 2, "step": 1},
                }},
            ]
            result = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY, "--project", str(project)],
                input="".join(json.dumps(r) + "\n" for r in requests),
                text=True, capture_output=True, timeout=30, check=True,
            )
            responses = [json.loads(line) for line in result.stdout.splitlines()]
            self.assertFalse(responses[1]["result"]["isError"])
            self.assertEqual(len(responses[1]["result"]["structuredContent"]["frames"]), 3)
            self.assertTrue((mcp_dir / "frame_000002.png").is_file())

    def test_mcp_async_render_job_contract(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            output = root / "async-mcp.png"
            process = subprocess.Popen(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                text=True, encoding="utf-8",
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
                request(1, "initialize", {"protocolVersion": "2025-06-18"})
                process.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
                process.stdin.flush()
                started = request(2, "tools/call", {"name": "ezee_render_start", "arguments": {
                    "path": str(output), "settings": small_settings(),
                }})["structuredContent"]
                self.assertEqual((started["state"], started["completed_rows"], started["progress"]),
                                 ("queued", 0, 0.0))
                self.assertEqual((started["width"], started["total_rows"], started["samples"]), (48, 32, 1))
                self.assertEqual(started["camera"]["position"], small_settings()["camera"]["position"])
                status = started
                request_id = 3
                deadline = time.monotonic() + 10.0
                while status["state"] not in {"completed", "failed", "cancelled"}:
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        self.fail(f"Render job did not reach a terminal state within 10 seconds: {status}")
                    time.sleep(min(0.02, remaining))
                    status = request(request_id, "tools/call", {"name": "ezee_render_job", "arguments": {
                        "job_id": started["job_id"],
                    }})["structuredContent"]
                    request_id += 1
                self.assertEqual(status["state"], "completed", status)
                self.assertTrue(output.is_file())
                self.assertEqual(status["result"]["renderer"], "ezee-cpu-path-tracer")
            finally:
                process.stdin.close()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                    self.fail("MCP async render server did not exit on EOF")
