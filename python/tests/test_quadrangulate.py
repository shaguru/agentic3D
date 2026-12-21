"""Selected-triangle pairing through the real agent-facing interfaces."""
from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator
from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ObjectHandle

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def triangles(app):
    plane = app.create_plane("Triangulated grid", width=6, length=4,
                             segments_x=3, segments_y=2)
    source = plane.inspect()["mesh"]
    change = app.triangulate_faces(plane, [face["id"] for face in source["faces"]])
    return plane, change["change"]["selected_faces"], source


class QuadrangulateTests(unittest.TestCase):
    def test_history_dry_run_atomic_rejection_reopen_and_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            plane, faces, original = triangles(app)
            source = copy.deepcopy(plane.inspect()["mesh"])
            before = app.inspect()["digest"]
            command = {"command": "mesh.quadrangulate_faces", "args": {
                "object_id": int(plane), "face_ids": list(reversed(faces))}}
            predicted = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect()["digest"], before)
            result = plane.quadrangulate_faces(list(reversed(faces)))
            self.assertEqual(predicted["results"][0]["data"], result)
            mesh = plane.inspect()["mesh"]
            self.assertEqual(mesh["vertices"], original["vertices"])
            self.assertEqual(len(mesh["faces"]), len(original["faces"]))
            self.assertTrue(all(len(face["vertices"]) == 4 for face in mesh["faces"]))
            self.assertEqual(set(result["change"]["removed_faces"]), set(faces))
            for face in mesh["faces"]:
                for index, vertex in enumerate(face["vertices"]):
                    expected = next(source["uv0"][str(parent["id"])][parent["vertices"].index(vertex)]
                                    for parent in source["faces"] if vertex in parent["vertices"])
                    self.assertEqual(mesh["uv0"][str(face["id"])][index], expected)
            after = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            state, journal = app.inspect(), app.command_log()
            for invalid in ([], [faces[0]], [faces[0], faces[0]], [999999]):
                with self.assertRaises(EzeeError):
                    app.quadrangulate_faces(plane, invalid)
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), journal)
            app.redo()
            self.assertEqual(app.inspect()["digest"], after)
            project = Path(folder) / "quads.ezee"
            app.save(project)
            journal = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(journal["base"]), encoding="utf-8")
            for path, replay in ((project, False), (base, True)):
                with Client(BINARY, project=path) as reopened:
                    if replay:
                        reopened.replay_command_log(journal)
                    self.assertEqual(reopened.inspect()["digest"], after)
                    self.assertEqual(reopened.object(int(plane))["mesh"], mesh)

    def test_generated_cli_and_mcp_share_the_command_schema_and_result(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            project = folder / "triangles.ezee"
            with Client(BINARY) as app:
                plane, faces, _ = triangles(app)
                app.save(project)
                args = {"object_id": int(plane), "face_ids": faces}
                entry = app.command_registry("mesh.quadrangulate_faces", include_schemas=True)["commands"][0]
                Draft7Validator(entry["input_schema"]).validate(args)
                expected = app.commands.mesh_quadrangulate_faces(**args)
                expected_mesh = plane.inspect()["mesh"]
            commands = folder / "commands.json"
            commands.write_text(json.dumps([{"command": entry["name"], "args": args}]), encoding="utf-8")
            cli = subprocess.run([BINARY, "run", str(project), str(commands), "--dry-run"],
                                 check=True, capture_output=True, text=True, timeout=30)
            self.assertEqual(json.loads(cli.stdout)["results"][0]["data"], expected)
            process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                        "--project", str(project)], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, text=True, encoding="utf-8")
            request_id = 0
            try:
                def call(name, arguments=None):
                    nonlocal request_id
                    request_id += 1
                    process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": request_id,
                        "method": "tools/call", "params": {"name": name, "arguments": arguments or {}}}) + "\n")
                    process.stdin.flush()
                    response = json.loads(process.stdout.readline())
                    self.assertNotIn("error", response)
                    result = response["result"]
                    self.assertFalse(result["isError"], result)
                    return result["structuredContent"]
                self.assertEqual(call("ezee_commands", {"name": entry["name"], "include_schemas": True})["commands"], [entry])
                state = call("ezee_inspect")
                result = call("ezee_execute", {"project_id": state["project_id"],
                    "expected_revision": state["revision"], "commands": [
                        {"command": entry["name"], "args": args}]})
                Draft7Validator(entry["output_schema"]).validate(result["results"][0])
                self.assertEqual(result["results"][0]["data"], expected)
                self.assertEqual(call("ezee_object", {"object_id": int(plane)})["mesh"], expected_mesh)
            finally:
                process.terminate()
                process.wait(timeout=5)
                process.stdin.close()
                process.stdout.close()

    def test_uv_seam_is_preserved_when_it_is_the_only_shared_edge(self):
        with Client(BINARY) as app:
            plane = app.create_plane("Protected diagonal")
            quads = [face["id"] for face in plane.inspect()["mesh"]["faces"]]
            result = app.triangulate_faces(plane, quads)
            faces = result["change"]["selected_faces"]
            uv = plane.inspect()["mesh"]["uv0"][str(faces[-1])]
            app.uv_set(plane, [{"face_id": faces[-1], "corners": [[u+2, v] for u, v in uv]}])
            before, journal = app.inspect(), app.command_log()
            with self.assertRaises(EzeeError):
                app.quadrangulate_faces(plane, faces)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), journal)


class AsyncQuadrangulateTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_client_and_handle_use_explicit_triangle_ids(self):
        async with AsyncClient(BINARY) as app:
            plane = await app.create_plane("Async triangles")
            face_ids = [face["id"] for face in (await plane.inspect())["mesh"]["faces"]]
            split = await app.command("mesh.triangulate_faces", object_id=int(plane), face_ids=face_ids)
            triangles = split["change"]["selected_faces"]
            result = await plane.quadrangulate_faces(triangles)
            self.assertEqual(len(result["change"]["created_faces"]), 1)
            await app.undo()
            result = await app.quadrangulate_faces(plane, list(reversed(triangles)))
            self.assertEqual(len(result["change"]["created_faces"]), 1)
        for cls in (Client, ObjectHandle, AsyncClient, AsyncObjectHandle):
            typing.get_type_hints(cls.quadrangulate_faces)
