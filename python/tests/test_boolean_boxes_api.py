"""Real CLI/Python/MCP parity for the bounded intersecting-box kernel."""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" / ("ezee.exe" if os.name == "nt" else "ezee")))


def pair(app: Client) -> tuple[int, int]:
    target = int(app.create_cube("Box target", 2.0))
    operand = int(app.create_cube("Box operand", 2.0))
    app.transform_components(operand, {"vertices": list(range(1, 9))}, {
        "translation": [1.0, 0.0, 0.0], "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0],
    })
    return target, operand


def command(target: int, operand: int, operation: str) -> dict:
    return {"command": "mesh.boolean_boxes", "args": {
        "target_object_id": target, "operand_object_id": operand, "operation": operation,
    }}


class BooleanBoxesApiTests(unittest.TestCase):
    def test_generated_python_lifecycle_and_atomic_failure(self) -> None:
        for operation, volume in [("union", 12.0), ("intersection", 4.0), ("difference", 4.0)]:
            with self.subTest(operation=operation), tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
                target, operand = pair(app)
                before = app.inspect()
                wire = command(target, operand, operation)
                preview = app.batch([wire], dry_run=True)
                self.assertEqual(app.inspect(), before)
                result = app.commands.mesh_boolean_boxes(**wire["args"])
                self.assertEqual(result, preview["results"][0]["data"])
                self.assertAlmostEqual(result["mesh"]["volume"], volume)
                self.assertEqual(result["mesh"]["boundary_edges"], 0)
                self.assertEqual(len(result["face_sources"]), result["mesh"]["faces"])
                after = app.inspect()
                self.assertEqual(after["object_count"], 1)
                app.undo()
                self.assertEqual(app.inspect()["digest"], before["digest"])
                app.redo()
                self.assertEqual(app.inspect()["digest"], after["digest"])
                path = Path(folder) / "box.ezee"
                app.save(path)
                with Client(BINARY, project=path) as reopened:
                    self.assertEqual(reopened.inspect()["digest"], after["digest"])
                before_failure = app.inspect()
                with self.assertRaises(EzeeError) as missing:
                    app.commands.mesh_boolean_boxes(**wire["args"])
                self.assertEqual(missing.exception.code, "object_not_found")
                self.assertEqual(app.inspect(), before_failure)

    def test_cli_and_mcp_match_all_operation_results(self) -> None:
        for operation in ["union", "intersection", "difference"]:
            with self.subTest(operation=operation), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                source = root / "source.ezee"
                with Client(BINARY) as app:
                    target, operand = pair(app)
                    wire = command(target, operand, operation)
                    app.save(source)
                    before = app.inspect()
                    predicted = app.batch([wire], dry_run=True)
                    applied = app.batch([wire])
                commands = root / "commands.json"
                commands.write_text(json.dumps([wire]), encoding="utf-8")
                for dry_run in [True, False]:
                    project = root / ("dry.ezee" if dry_run else "commit.ezee")
                    shutil.copyfile(source, project)
                    args = [BINARY, "run", str(project), str(commands)] + (["--dry-run"] if dry_run else [])
                    cli = json.loads(subprocess.run(args, capture_output=True, text=True, check=True, timeout=30).stdout)
                    expected = predicted if dry_run else applied
                    self.assertEqual(cli["results"], expected["results"])
                    self.assertEqual(cli["digest"], expected["digest"])
                with Client(BINARY, project=source) as app:
                    server = Server(app)
                    for dry_run in [True, False]:
                        response = server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
                            "name": "ezee_execute", "arguments": {
                                "project_id": before["project_id"], "expected_revision": before["revision"],
                                "commands": [wire], "dry_run": dry_run,
                            },
                        }})["result"]
                        self.assertFalse(response["isError"])
                        expected = predicted if dry_run else applied
                        self.assertEqual(response["structuredContent"]["results"], expected["results"])
                        self.assertEqual(response["structuredContent"]["digest"], expected["digest"])
                        if dry_run:
                            self.assertEqual(app.inspect(), before)


class AsyncBooleanBoxesApiTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_generated_intersection_matches_prediction(self) -> None:
        async with AsyncClient(BINARY) as app:
            target = int(await app.create_cube("Target", 2.0))
            operand = int(await app.create_cube("Operand", 2.0))
            await app.command("mesh.transform_components", object_id=operand, targets={"vertices": list(range(1, 9))},
                              transform={"translation": [1.0, 0.0, 0.0], "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0]})
            before = await app.inspect()
            wire = command(target, operand, "intersection")
            preview = await app.batch([wire], dry_run=True)
            self.assertEqual(await app.inspect(), before)
            result = await app.commands.mesh_boolean_boxes(**wire["args"])
            self.assertEqual(result, preview["results"][0]["data"])
            self.assertAlmostEqual(result["mesh"]["volume"], 4.0)


if __name__ == "__main__":
    unittest.main()
