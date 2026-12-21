"""Read-only mesh diagnostics through CLI, JSON-RPC, Python, and MCP."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from ezee import Client, EzeeError
from jsonschema import Draft7Validator

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" / "ezee.exe"))


class DiagnosticsTests(unittest.TestCase):
    def test_python_rpc_and_cli_report_boundary_and_warped_meshes(self):
        with tempfile.TemporaryDirectory() as directory, Client(BINARY) as app:
            project = Path(directory) / "diagnostics.ezee"
            object_id = app.create_cube("Diagnostic fixture")
            app.delete_faces(object_id, [9])
            app.save(project)
            before = app.inspect()
            journal = app.command_log()
            description = app.request("protocol.describe")
            input_validator = Draft7Validator(description["mesh_diagnostics_input_schema"])
            output_validator = Draft7Validator(description["mesh_diagnostics_output_schema"])
            report = app.mesh_diagnostics(object_id)
            input_validator.validate({"object_id": object_id})
            output_validator.validate(report)
            for invalid in [{}, {"object_id": object_id, "mesh": app.object(object_id)["mesh"]},
                            {"object_id": object_id, "target": "source", "frame": 1}]:
                self.assertFalse(input_validator.is_valid(invalid))
            self.assertTrue(report["diagnostics"]["valid_editable"])
            self.assertEqual(report["diagnostics"]["stats"]["boundary_edges"], 4)
            self.assertTrue(any(issue["code"] == "boundary_edge" for issue in report["diagnostics"]["issues"]))

            mesh = app.object(object_id)["mesh"]
            vertex = next(item for item in mesh["vertices"] if item["id"] == 6)
            vertex["position"][2] += 0.4
            raw = app.mesh_diagnostics(mesh=mesh)
            output_validator.validate(raw)
            self.assertEqual(app.inspect(), before)
            self.assertEqual(app.command_log(), journal)
            self.assertEqual(app.project_id, before["project_id"])
            self.assertEqual(app.revision, before["revision"])
            self.assertFalse(raw["diagnostics"]["valid_editable"])
            self.assertTrue(raw["diagnostics"]["valid_renderable"])
            warped = next(issue for issue in raw["diagnostics"]["issues"]
                          if issue["code"] == "non_planar_face")
            self.assertIn("Flatten", warped["suggestion"])
            with self.assertRaises(EzeeError) as error:
                app.mesh_diagnostics(object_id, target="source", frame=1)
            self.assertEqual(error.exception.code, "invalid_argument")

            cli = subprocess.run([BINARY, "diagnostics", str(project), str(object_id), "--json"],
                                 check=True, capture_output=True, text=True)
            cli_report = json.loads(cli.stdout)[0]
            self.assertEqual(cli_report["diagnostics"], report["diagnostics"])

    def test_raw_fixture_cli_json_and_human_reports_preserve_the_files(self):
        # Stable component IDs and concrete fixes are part of the fixture contract.
        errors = {
            "degenerate-face": ("degenerate_face", [1, 2, 3], [4], "zero area", "non-collinear"),
            "non-manifold-edge": ("non_manifold_edge", [1, 2], [6, 7, 8], "3 incident faces", "remove extra incident faces"),
            "bow-tie-vertex": ("non_manifold_vertex", [1], [6, 7], "disconnected face fans", "Separate overlapping surface fans"),
        }
        for name in ["triangle", "ngon", "pole", "open-box", "closed-box", *errors]:
            path = ROOT / "examples/mesh-fixtures" / (name + ".json")
            before = path.read_bytes()
            with self.subTest(name=name), Client(BINARY) as app:
                raw = app.mesh_diagnostics(mesh=json.loads(before))
                cli = subprocess.run([BINARY, "diagnose-mesh", str(path), "--json"],
                                     check=True, capture_output=True, text=True)
                report = json.loads(cli.stdout)
                self.assertEqual(report, raw["diagnostics"])
                human = subprocess.run([BINARY, "diagnose-mesh", str(path)],
                                       check=True, capture_output=True, text=True).stdout
                valid = name not in errors
                self.assertEqual(report["valid_editable"], valid)
                self.assertEqual(report["valid_renderable"], valid)
                flag = str(valid).lower()
                self.assertIn(f"Editable: {flag} | Renderable: {flag}", human)
                for issue in report["issues"]:
                    self.assertIn(issue["code"], human)
                    self.assertIn(issue["message"], human)
                    self.assertIn(issue["suggestion"], human)
                failures = [issue for issue in report["issues"] if issue["severity"] == "error"]
                if valid:
                    self.assertEqual(failures, [])
                else:
                    code, vertex_ids, face_ids, cause, fix = errors[name]
                    self.assertEqual([issue["code"] for issue in failures], [code])
                    issue = failures[0]
                    self.assertEqual(issue["vertex_ids"], vertex_ids)
                    self.assertEqual(issue["face_ids"], face_ids)
                    self.assertIn(cause, issue["message"])
                    self.assertIn(fix, issue["suggestion"])
                if name in {"open-box", "closed-box"}:
                    self.assertEqual(report["stats"]["vertices"], 8)
                    self.assertEqual(report["stats"]["edges"], 12)
                    if name == "open-box":
                        self.assertEqual(report["stats"]["faces"], 5)
                        self.assertEqual(report["stats"]["boundary_edges"], 4)
                        self.assertEqual({(i["severity"], i["code"], *i["vertex_ids"])
                                          for i in report["issues"]},
                                         {("warning", "boundary_edge", a, b)
                                          for a, b in [(5, 6), (5, 8), (6, 7), (7, 8)]})
                    else:
                        self.assertEqual(report["stats"]["faces"], 6)
                        self.assertEqual(report["stats"]["boundary_edges"], 0)
                        self.assertEqual(report["issues"], [])
                self.assertEqual(path.read_bytes(), before)

    def test_mcp_discovers_and_executes_read_only_diagnostics(self):
        mesh = json.loads((ROOT / "examples/mesh-fixtures/open-box.json").read_text())
        requests = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                "name": "ezee_diagnostics", "arguments": {"mesh": mesh}}},
        ]
        result = subprocess.run([sys.executable, "-m", "ezee.mcp", "--binary", BINARY],
                                input="".join(json.dumps(request) + "\n" for request in requests),
                                capture_output=True, text=True, check=True)
        responses = [json.loads(line) for line in result.stdout.splitlines()]
        tools = {tool["name"]: tool for tool in responses[1]["result"]["tools"]}
        self.assertTrue(tools["ezee_diagnostics"]["annotations"]["readOnlyHint"])
        self.assertFalse(responses[2]["result"]["isError"])
        self.assertTrue(responses[2]["result"]["structuredContent"]["diagnostics"]["valid_editable"])


if __name__ == "__main__":
    unittest.main()
