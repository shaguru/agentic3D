"""Explicit OBJ conversion across the real service, CLI, async SDK and MCP."""
from __future__ import annotations
import asyncio
import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from jsonschema import Draft7Validator
from ezee import AsyncClient, Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))
OBJ = """o Centimeter panel
v 100 0 200
v 300 0 200
v 100 0 500
v 90000 90000 90000
vn 0 -1 0
f 1//1 2//1 3//1
"""


def fixture(folder):
    path = Path(folder) / "centimeters.obj"
    path.write_text(OBJ, encoding="utf-8")
    return path


class ObjOptionsTests(unittest.TestCase):
    def assert_converted(self, mesh):
        expected = [[1, -2, 0], [3, -2, 0], [1, -5, 0]]
        self.assertEqual(len(mesh["vertices"]), 3)
        for vertex, target in zip(mesh["vertices"], expected):
            for actual, value in zip(vertex["position"], target):
                self.assertAlmostEqual(actual, value, places=5)
        for corners in mesh["corner_normals"].values():
            self.assertEqual(corners, [[0, 0, -1]] * 3)

    def test_conversion_report_numeric_geometry_history_and_source_free_replay(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            path = fixture(folder)
            before = app.inspect()["digest"]
            result = app.import_obj(path, meters_per_unit=0.01, up_axis="y")
            report = result["report"]["conversion"]
            self.assertEqual(report["basis"], [[1, 0, 0], [0, 0, -1], [0, 1, 0]])
            self.assertTrue(report["applied"])
            self.assertEqual(report["bounds_before"], {"min": [100, 0, 200], "max": [300, 0, 500]})
            for key, target in [("min", [1, -5, 0]), ("max", [3, -2, 0])]:
                for actual, value in zip(report["bounds_after"][key], target):
                    self.assertAlmostEqual(actual, value, places=5)
            self.assert_converted(app.object(1)["mesh"])
            digest = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], before)
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)
            saved, base = Path(folder) / "converted.ezee", Path(folder) / "base.ezee"
            app.save(saved)
            log = app.command_log()
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            path.unlink()
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(log)
                self.assertEqual(replay.inspect()["digest"], digest)
                self.assert_converted(replay.object(1)["mesh"])
            with Client(BINARY, project=saved) as opened:
                self.assertEqual(opened.inspect()["digest"], digest)

    def test_omitted_defaults_and_explicit_identity_preserve_exact_mesh(self):
        with tempfile.TemporaryDirectory() as folder:
            path = fixture(folder)
            meshes = []
            for options in [None, {}, {"meters_per_unit": 1, "up_axis": "z"}]:
                with Client(BINARY) as app:
                    params = {"path": str(path), "project_id": app.project_id,
                              "expected_revision": app.revision}
                    if options is not None:
                        params["options"] = options
                    result = app.request("project.import_obj", params)
                    self.assertFalse(result["report"]["conversion"]["applied"])
                    meshes.append(app.object(1)["mesh"])
            self.assertEqual(meshes[0], meshes[1])
            self.assertEqual(meshes[0], meshes[2])

    def test_invalid_options_reject_without_changing_redo_or_journal(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            path = fixture(folder)
            app.create_cube("Retained redo")
            app.undo()
            state, log = app.inspect(), app.command_log()
            for options in [{"meters_per_unit": 0}, {"meters_per_unit": -1},
                            {"meters_per_unit": 1e-9}, {"meters_per_unit": 1e9},
                            {"up_axis": "Y"}, {"up_axis": "invalid"},
                            {"unexpected": True}, {"meters_per_unit": "0.01"}, None]:
                with self.subTest(options=options), self.assertRaises(EzeeError):
                    app.request("project.import_obj", {"path": str(path),
                        "project_id": app.project_id, "expected_revision": app.revision,
                        "options": options})
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), log)
            app.redo()
            self.assertEqual(len(app.inspect()["objects"]), 1)

    def test_cli_flags_report_and_strict_failure_without_output(self):
        with tempfile.TemporaryDirectory() as folder:
            path = fixture(folder)
            output = Path(folder) / "converted.ezee"
            result = subprocess.run([BINARY, "import-obj", str(path), str(output),
                "--meters-per-unit", "0.01", "--up-axis", "y"],
                capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue(json.loads(result.stdout)["conversion"]["applied"])
            with Client(BINARY, project=output) as opened:
                self.assert_converted(opened.object(1)["mesh"])
            kept = output.read_bytes()
            duplicate = subprocess.run([BINARY, "import-obj", str(path), str(output),
                "--up-axis", "x"], capture_output=True, text=True, timeout=30)
            self.assertNotEqual(duplicate.returncode, 0)
            self.assertEqual(output.read_bytes(), kept)
            for index, flags in enumerate([
                ["--meters-per-unit"], ["--up-axis", "Y"], ["--unknown", "x"],
                ["--meters-per-unit", "NaN"], ["--meters-per-unit", "0"],
                ["--up-axis", "y", "--up-axis", "z"],
                ["--meters-per-unit", "1", "--meters-per-unit", "2"],
            ]):
                rejected = Path(folder) / f"rejected-{index}.ezee"
                process = subprocess.run([BINARY, "import-obj", str(path), str(rejected), *flags],
                    capture_output=True, text=True, timeout=30)
                self.assertNotEqual(process.returncode, 0, flags)
                self.assertFalse(rejected.exists(), flags)

    def test_mcp_uses_actual_nested_schema_and_returns_conversion(self):
        with tempfile.TemporaryDirectory() as folder:
            path = fixture(folder)
            arguments = {"path": str(path), "options": {"meters_per_unit": 0.01, "up_axis": "y"}}
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_import_obj", "arguments": arguments}},
            ]
            process = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                input="".join(json.dumps(request) + "\n" for request in requests),
                capture_output=True, text=True, check=True, timeout=30)
            responses = [json.loads(line) for line in process.stdout.splitlines()]
            tool = next(tool for tool in responses[1]["result"]["tools"] if tool["name"] == "ezee_import_obj")
            schema = tool["inputSchema"]
            Draft7Validator.check_schema(schema)
            Draft7Validator(schema).validate(arguments)
            bad = copy.deepcopy(arguments)
            bad["options"]["up_axis"] = "w"
            self.assertTrue(list(Draft7Validator(schema).iter_errors(bad)))
            result = responses[2]["result"]
            self.assertFalse(result["isError"])
            self.assertEqual(result["structuredContent"]["report"]["conversion"]["up_axis"], "y")

    def test_async_import_keeps_explicit_options(self):
        with tempfile.TemporaryDirectory() as folder:
            path = fixture(folder)
            async def run():
                async with AsyncClient(BINARY) as app:
                    result = await app.import_obj(path, meters_per_unit=0.01, up_axis="y")
                    self.assertTrue(result["report"]["conversion"]["applied"])
                    self.assert_converted((await app.object(1))["mesh"])
            asyncio.run(run())
