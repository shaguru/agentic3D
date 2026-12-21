"""Opt-in real native GPU process coverage: EZEE_NATIVE_TESTS=1."""
import json
import base64
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

from ezee import Client, EzeeError
from ezee.mcp import Server
from jsonschema import Draft7Validator


class LiveEditorTests(unittest.TestCase):
    @unittest.skipUnless(os.environ.get("EZEE_NATIVE_TESTS") == "1", "requires native GPU smoke opt-in")
    def test_python_and_mcp_share_native_scene_history_render_and_save(self):
        root = Path(__file__).resolve().parents[2]
        binary = os.environ.get("EZEE_BINARY", str(root / "target/debug" / ("ezee.exe" if os.name == "nt" else "ezee")))
        native = os.environ.get("EZEE_APP_BINARY", str(root / "target/debug" / ("ezee-app.exe" if os.name == "nt" else "ezee-app")))
        with tempfile.TemporaryDirectory() as folder:
            temp = Path(folder)
            output = Path(os.environ.get("EZEE_NATIVE_CAPTURE_DIR", folder)).resolve()
            output.mkdir(parents=True, exist_ok=True)
            bridge = temp / "agent.json"
            capture = output / "live-agent.png"
            project = output / "live-agent-saved.ezee"
            rendered = output / "live-agent-render.png"
            with (temp / "native.log").open("w+", encoding="utf-8") as log:
                process = subprocess.Popen([native, "--agent-bridge", str(bridge),
                    "--smoke", str(capture), "--smoke-agent-bridge"], stdout=log, stderr=log)
                try:
                    deadline = time.monotonic() + 20
                    while not bridge.exists():
                        if process.poll() is not None or time.monotonic() > deadline:
                            log.seek(0)
                            self.fail("native bridge did not start: " + log.read())
                        time.sleep(.03)
                    with Client(bridge=bridge) as first, Client(bridge=bridge) as second:
                        original = first.inspect()
                        generated_actions = {
                            "ui.frame_all": first.actions.ui_frame_all,
                            "ui.face_mode": first.actions.ui_face_mode,
                            "ui.view_front": first.actions.ui_view_front,
                        }
                        for action, invoke in generated_actions.items():
                            native_result = invoke()
                            self.assertEqual(native_result["action"], action)
                            self.assertFalse(native_result["revision_changed"])
                            self.assertEqual(native_result["revision"], original["revision"])
                        diagnostics = first.mesh_diagnostics(1)
                        self.assertTrue(diagnostics["diagnostics"]["valid_renderable"])
                        self.assertEqual(first.inspect(), original)
                        self.assertTrue(original["editor"]["shared_document"])
                        self.assertTrue(original["editor"]["dirty"])
                        summary = first.summary(target="source", max_objects=1)
                        wireframe = first.snapshot(target="source", max_objects=1,
                                                   max_vertices=4, max_edges=3)
                        self.assertEqual(summary["digest"], original["digest"])
                        self.assertEqual(summary["editor"], original["editor"])
                        self.assertTrue(wireframe["truncated"])
                        self.assertLessEqual(wireframe["returned_vertices"], 4)
                        self.assertLessEqual(wireframe["returned_edges"], 3)
                        review_server = Server(first)
                        for tool_name, arguments in (
                                ("ezee_summary", {"target": "source", "max_objects": 1}),
                                ("ezee_snapshot", {"target": "source", "max_objects": 1,
                                                   "max_vertices": 4, "max_edges": 3})):
                            review = review_server.handle({"jsonrpc": "2.0", "id": 90,
                                "method": "tools/call", "params": {
                                    "name": tool_name, "arguments": arguments}})["result"]
                            self.assertFalse(review["isError"], review)
                            tool = next(tool for tool in review_server.tools if tool["name"] == tool_name)
                            Draft7Validator(tool["outputSchema"]).validate(review["structuredContent"])
                            self.assertEqual(review["structuredContent"],
                                             summary if tool_name == "ezee_summary" else wireframe)
                        self.assertEqual(first.inspect(), original)
                        first.command("scene.rename", object_id=1, name="Live agent model")
                        with self.assertRaises(EzeeError) as stale:
                            second.create_cube("Stale write")
                        self.assertEqual(stale.exception.code, "revision_conflict")
                        rediscovered = second.snapshot(target="source")
                        self.assertEqual(rediscovered["summary"]["digest"], first.inspect()["digest"])
                        self.assertEqual(second.revision, rediscovered["summary"]["revision"])
                        second.command("scene.rename", object_id=1, name="Second client")
                        first.inspect()
                        first.undo()
                        self.assertEqual(first.object(1)["name"], "Live agent model")
                        first.redo()
                        self.assertEqual(first.object(1)["name"], "Second client")
                        first.add_bevel(1, .3, segments=6, edge_mask=[
                            {"from": 2, "to": 6}, {"from": 5, "to": 6}, {"from": 6, "to": 7}])
                        before = first.inspect()
                        with self.assertRaises(EzeeError) as dirty:
                            first.request("project.open", {"project_id": first.project_id,
                                "expected_revision": first.revision, "path": str(project)})
                        self.assertEqual(dirty.exception.code, "document_dirty")
                        self.assertEqual(first.inspect(), before)
                        guard = {"project_id": before["project_id"], "expected_revision": before["revision"]}
                        requests = [
                            {"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{}},
                            {"jsonrpc":"2.0", "id":2, "method":"tools/call", "params":{"name":"ezee_execute", "arguments":{
                                **guard, "commands":[
                                    {"command":"material.create", "args":{"material":{"name":"Live teal", "base_color":[.035,.3,.38,1.0], "metallic":.2, "roughness":.4}}},
                                    {"command":"material.assign", "args":{"object_id":1, "material":"Live teal"}},
                                    {"command":"scene.rename", "args":{"object_id":1, "name":"Python + MCP shared scene"}},
                                ]}}},
                            {"jsonrpc":"2.0", "id":3, "method":"tools/call", "params":{"name":"ezee_inspect"}},
                        ]
                        mcp = subprocess.run([sys.executable, "-m", "ezee.mcp", "--bridge", str(bridge)],
                            input="".join(json.dumps(r) + "\n" for r in requests), text=True,
                            capture_output=True, timeout=20, check=True)
                        responses = [json.loads(line)["result"] for line in mcp.stdout.splitlines()]
                        self.assertIn("shares the connected native editor", responses[0]["instructions"])
                        self.assertFalse(responses[1]["isError"])
                        self.assertEqual(responses[2]["structuredContent"]["digest"], first.inspect()["digest"])
                        self.assertEqual(first.object(1)["material"], "Live teal")
                        basis = first.object(1)["mesh"]
                        moved = first.transform_components(1, {"faces": [10]}, {
                            "translation": [0, 0, .2], "rotation_degrees": [0, 0, 0], "scale": [1, 1, 1]})
                        self.assertEqual(moved["vertex_ids"], [5, 6, 7, 8])
                        self.assertEqual(first.object(1)["mesh"]["faces"], basis["faces"])
                        moved_digest = first.inspect()["digest"]
                        first.undo()
                        self.assertEqual(first.object(1)["mesh"], basis)
                        first.redo()
                        self.assertEqual(first.inspect()["digest"], moved_digest)
                        obj_path = temp / "live-import.obj"
                        obj_path.write_text("o Imported panel\nv 2 0 0\nv 3 0 0\nv 2 1 0\nf 1 2 3\n", encoding="utf-8")
                        imported = first.import_obj(obj_path)
                        self.assertEqual(imported["report"]["object_count"], 1)
                        imported_id = imported["report"]["object_ids"][0]
                        self.assertEqual(first.object(imported_id)["name"], "Imported panel")
                        imported_digest = first.inspect()["digest"]
                        first.undo()
                        first.redo()
                        self.assertEqual(first.inspect()["digest"], imported_digest)
                        obj_path.unlink()
                        settings = first.inspect()["render_settings"]
                        settings.update(width=160, height=120, samples=1, max_bounces=0)
                        snapshot = first.inspect()
                        async_output = output / "live-agent-async.png"
                        first.render_subscribe()
                        started = first.render_start(async_output, settings=settings, overwrite=True)
                        events = []
                        async_deadline = time.monotonic() + 20
                        async_status = started
                        while async_status["state"] not in {"completed", "failed", "cancelled"}:
                            events.extend(first.poll_events())
                            async_status = first.render_job(started["job_id"])
                            self.assertLess(time.monotonic(), async_deadline)
                            time.sleep(.02)
                        while not any(
                            event.get("method") == "render.job.progress"
                            and event["params"]["status"]["job_id"] == started["job_id"]
                            and event["params"]["status"]["state"] == "completed"
                            for event in events
                        ) and time.monotonic() < async_deadline:
                            events.extend(first.poll_events())
                            time.sleep(.02)
                        self.assertTrue(async_output.is_file())
                        self.assertTrue(any(
                            event.get("method") == "render.job.progress"
                            and event["params"]["status"]["job_id"] == started["job_id"]
                            and event["params"]["status"]["state"] == "completed"
                            for event in events
                        ))
                        first.render_unsubscribe()
                        image = first.render(rendered, settings=settings, overwrite=True)
                        self.assertEqual(image["revision"], snapshot["revision"])
                        self.assertEqual(image["project_id"], snapshot["project_id"])
                        self.assertEqual(rendered.read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
                        inline_path = output / "live-agent-inline.png"
                        inline = Server(first).handle({"jsonrpc": "2.0", "id": 99,
                            "method": "tools/call", "params": {"name": "ezee_render", "arguments": {
                                "path": str(inline_path), "settings": settings,
                                "overwrite": True, "include_image": True,
                            }}})["result"]
                        self.assertFalse(inline["isError"], inline)
                        self.assertEqual(inline["structuredContent"]["revision"], snapshot["revision"])
                        self.assertEqual(inline["content"][1]["type"], "image")
                        self.assertEqual(base64.b64decode(inline["content"][1]["data"]), inline_path.read_bytes())
                        digest = first.inspect()["digest"]
                        journal = first.command_log()
                        self.assertEqual(journal, second.command_log())
                        self.assertEqual(journal["final_digest"], digest)
                        self.assertTrue({"python", "mcp"}.issubset({
                            entry["origin"]["client"] for entry in journal["entries"]}))
                        self.assertIn("undo", [entry["operation"]["type"] for entry in journal["entries"]])
                        journal_path = output / "live-agent-journal.json"
                        replay_path = temp / "live-agent-replayed.ezee"
                        first.save_command_log(journal_path, overwrite=True)
                        subprocess.run([binary, "replay", str(journal_path), str(replay_path)],
                                       check=True, capture_output=True, text=True, timeout=20)
                        with Client(binary, project=replay_path) as replayed:
                            self.assertEqual(replayed.inspect()["digest"], digest)
                        create_form = first.actions.ui_create_primitive()
                        self.assertFalse(create_form["revision_changed"])
                        self.assertEqual(first.inspect()["digest"], digest)
                        first.save(project)  # completes this isolated native smoke fixture
                    process.wait(timeout=20)
                    if process.returncode != 0:
                        log.seek(0)
                        self.fail(log.read())
                    self.assertFalse(bridge.exists())
                    self.assertTrue(capture.exists())
                    with Client(binary, project=project) as reopened:
                        self.assertEqual(reopened.inspect()["digest"], digest)
                        self.assertEqual(reopened.object(1)["name"], "Python + MCP shared scene")
                    with Client(binary, project=capture.with_suffix(".ezee")) as captured:
                        self.assertEqual(captured.inspect()["digest"], digest)
                finally:
                    if process.poll() is None:
                        process.terminate()
                        process.wait(timeout=10)


if __name__ == "__main__":
    unittest.main()
