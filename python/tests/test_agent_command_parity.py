"""Real Python/MCP/CLI parity for multi-object selection and UV grid packing."""
from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from jsonschema import Draft7Validator

from ezee import Client, EzeeError


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get(
    "EZEE_BINARY",
    str(ROOT / "target" / "debug" / ("ezee.exe" if os.name == "nt" else "ezee")),
)
TARGET, PEER = 1, 2


def batch():
    return [
        {"command": "scene.select_objects", "args": {
            "object_ids": [PEER, TARGET], "operation": "replace", "active_object": PEER}},
        {"command": "mesh.uv_pack_grid", "args": {
            "object_id": TARGET, "face_ids": [10, 9], "padding": 0.1}},
    ]


def invalid_batch():
    # The first command changes the selection. The missing face in the second
    # command must roll it back, including its history and journal effects.
    return [
        {"command": "scene.select_objects", "args": {
            "object_ids": [TARGET], "operation": "replace"}},
        {"command": "mesh.uv_pack_grid", "args": {
            "object_id": TARGET, "face_ids": [99999]}},
    ]


def fixture(path):
    with Client(BINARY) as app:
        target = int(app.create_cube("Mapped target"))
        app.uv_set(target, [
            {"face_id": 9, "corners": [[2, 3], [6, 3], [6, 5], [2, 5]]},
            {"face_id": 10, "corners": [[-4, 2], [-3, 2], [-3, 4], [-4, 4]]},
            {"face_id": 11, "corners": [[7, 8], [8, 8], [8, 9], [7, 9]]},
        ])
        peer = int(app.create_cube("Selection peer"))
        assert (target, peer) == (TARGET, PEER)
        app.save(path)


def cli(*args, check=True):
    return subprocess.run(
        [BINARY, *map(str, args)], check=check,
        capture_output=True, text=True, encoding="utf-8", timeout=30,
    )


class McpClient:
    """Exercise the actual stdio MCP adapter with schema-checked successes."""

    def __init__(self, testcase, project):
        self.test = testcase
        self.project = project
        self.counter = 0

    def __enter__(self):
        self.process = subprocess.Popen(
            [sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
             "--project", str(self.project)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )
        self.tools = {entry["name"]: entry for entry in self.request("tools/list")["tools"]}
        return self

    def __exit__(self, *exc):
        self.process.terminate()
        self.process.wait(timeout=5)
        self.process.stdin.close()
        self.process.stdout.close()

    def request(self, method, params=None):
        self.counter += 1
        self.process.stdin.write(json.dumps({
            "jsonrpc": "2.0", "id": self.counter, "method": method, "params": params or {},
        }) + "\n")
        self.process.stdin.flush()
        response = json.loads(self.process.stdout.readline())
        self.test.assertEqual(response["id"], self.counter)
        self.test.assertNotIn("error", response, response)
        return response["result"]

    def call(self, name, arguments=None):
        result = self.request("tools/call", {"name": name, "arguments": arguments or {}})
        value = result["structuredContent"]
        self.test.assertEqual(json.loads(result["content"][0]["text"]), value)
        if result["isError"]:
            raise EzeeError(value["error"]["code"], value["error"]["message"])
        schema = self.tools[name].get("outputSchema")
        if schema:
            Draft7Validator(schema).validate(value)
        return value

    def guard(self):
        state = self.inspect()
        return {"project_id": state["project_id"], "expected_revision": state["revision"]}

    def inspect(self):
        return self.call("ezee_inspect")

    def object(self, object_id):
        return self.call("ezee_object", {"object_id": object_id})

    def batch(self, commands, *, dry_run=False):
        return self.call("ezee_execute", {**self.guard(), "commands": commands, "dry_run": dry_run})

    def command_log(self):
        return self.call("ezee_command_log")

    def undo(self):
        return self.call("ezee_undo", self.guard())

    def redo(self):
        return self.call("ezee_redo", self.guard())

    def save(self, path):
        return self.call("ezee_save", {**self.guard(), "path": str(path)})

    def replay_command_log(self, log, *, dry_run=False):
        return self.call("ezee_command_log_replay", {
            **self.guard(), "log": log, "dry_run": dry_run,
        })


class AgentCommandParityTests(unittest.TestCase):
    def test_generated_selection_methods_sort_ids_keep_focus_and_clear_components(self):
        with Client(BINARY) as app:
            a, b, c = [int(app.create_cube(name)) for name in ("A", "B", "C")]
            app.select_faces(a, [9])
            data = app.commands.scene_select_objects(
                object_ids=[c, a], operation="replace", active_object=a)
            self.assertEqual(data, {"ids": [a, c]})
            self.assertEqual(app.inspect()["selected_objects"], [a, c])
            self.assertEqual(app.inspect()["selection"], {
                "active_object": a, "vertices": [], "edges": [], "faces": [],
            })
            app.commands.scene_select_objects(object_ids=[b], operation="add")
            self.assertEqual(app.inspect()["selected_objects"], [a, b, c])
            self.assertEqual(app.inspect()["selection"]["active_object"], c)
            app.commands.scene_select_objects(object_ids=[b], operation="subtract")
            self.assertEqual(app.inspect()["selected_objects"], [a, c])
            self.assertEqual(app.inspect()["selection"]["active_object"], c)
            before = app.inspect()
            app.commands.scene_select_objects(object_ids=[c, a], operation="subtract")
            self.assertEqual(app.inspect()["selected_objects"], [])
            self.assertIsNone(app.inspect()["selection"]["active_object"])
            app.undo()
            self.assertEqual(app.inspect()["digest"], before["digest"])

    def test_generated_grid_packing_preserves_aspect_unselected_faces_and_editable_data(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "source.ezee"
            fixture(path)
            with Client(BINARY, project=path) as app:
                app.add_shape_key(TARGET, "Shape cage")
                app.add_bevel(TARGET, 0.1, segments=2)
                before = app.object(TARGET)
                data = app.commands.mesh_uv_pack_grid(
                    object_id=TARGET, face_ids=[10, 9], padding=0.1)
                self.assertEqual(data, {"ids": [TARGET]})
                after = app.object(TARGET)
                self.assertEqual(after["mesh"]["uv0"]["11"], before["mesh"]["uv0"]["11"])
                self.assertEqual(set(after["mesh"]["uv0"]), {"9", "10", "11"})
                for face, aspect in (("9", 2.0), ("10", 0.5)):
                    corners = after["mesh"]["uv0"][face]
                    u, v = list(zip(*corners))
                    self.assertAlmostEqual((max(u) - min(u)) / (max(v) - min(v)), aspect, places=5)
                    self.assertTrue(all(0 < value < 1 for corner in corners for value in corner))
                changed = copy.deepcopy(after)
                changed["mesh"]["uv0"] = before["mesh"]["uv0"]
                self.assertEqual(changed, before)
                app.undo()
                app.commands.mesh_uv_pack_grid(object_id=TARGET, face_ids=[9, 10], padding=0.1)
                self.assertEqual(app.object(TARGET), after, "input face ordering must not change the layout")
                app.undo()
                app.commands.mesh_uv_pack_grid(object_id=TARGET)
                default = app.object(TARGET)
                app.undo()
                app.commands.mesh_uv_pack_grid(object_id=TARGET, face_ids=[], padding=0.04)
                self.assertEqual(app.object(TARGET), default)

    def test_python_mcp_cli_commands_and_schemas_produce_identical_scene_state(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            path = folder / "source.ezee"
            fixture(path)
            source_bytes = path.read_bytes()
            with Client(BINARY, project=path) as app:
                before, journal = app.inspect(), app.command_log()
                dry = app.batch(batch(), dry_run=True)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)
                committed = app.batch(batch())
                self.assertEqual(dry["results"], committed["results"])
                expected, expected_object = app.inspect(), app.object(TARGET)
                entries = {name: app.command_registry(name, include_schemas=True)["commands"][0]
                           for name in ("scene.select_objects", "mesh.uv_pack_grid")}

            with McpClient(self, path) as app:
                self.assertEqual(app.inspect(), before)
                for name, entry in entries.items():
                    self.assertEqual(app.call("ezee_commands", {
                        "name": name, "include_schemas": True})["commands"], [entry])
                    self.assertEqual(json.loads(cli("commands", name, "--json").stdout)["commands"], [entry])
                journal = app.command_log()
                mcp_dry = app.batch(batch(), dry_run=True)
                self.assertEqual(app.inspect(), before)
                self.assertEqual(app.command_log(), journal)
                mcp_commit = app.batch(batch())
                self.assertEqual(mcp_dry["results"], dry["results"])
                self.assertEqual(mcp_commit["results"], committed["results"])
                for command, result in zip(batch(), mcp_commit["results"]):
                    entry = entries[command["command"]]
                    Draft7Validator(entry["input_schema"]).validate(command["args"])
                    Draft7Validator(entry["output_schema"]).validate(result)
                self.assertEqual(app.inspect(), expected)
                self.assertEqual(app.object(TARGET), expected_object)

            command_file = folder / "commands.json"
            command_file.write_text(json.dumps(batch()), encoding="utf-8")
            cli_dry = json.loads(cli("run", path, command_file, "--dry-run").stdout)
            self.assertEqual(cli_dry["results"], dry["results"])
            self.assertEqual(path.read_bytes(), source_bytes)
            self.assertFalse(path.with_suffix(".ezee.bak").exists())
            cli_commit = json.loads(cli("run", path, command_file).stdout)
            self.assertEqual(cli_commit["results"], committed["results"])
            self.assertEqual(json.loads(cli("inspect", path).stdout), expected)
            with Client(BINARY, project=path) as opened:
                self.assertEqual(opened.object(TARGET), expected_object)

    def test_python_and_mcp_lifecycle_preserve_redo_save_reopen_and_replay(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            path = folder / "source.ezee"
            fixture(path)
            for transport in ("python", "mcp"):
                with self.subTest(transport=transport):
                    session = Client(BINARY, project=path) if transport == "python" else McpClient(self, path)
                    output = folder / (transport + ".ezee")
                    with session as app:
                        before = app.inspect()
                        source_object = app.object(TARGET)
                        app.batch(batch())
                        after, edited = app.inspect(), app.object(TARGET)
                        app.undo()
                        self.assertEqual(app.inspect()["digest"], before["digest"])
                        self.assertEqual(app.object(TARGET), source_object)
                        app.save(output)
                        saved_bytes = output.read_bytes()
                        untouched, journal = app.inspect(), app.command_log()
                        for dry_run in (False, True):
                            with self.assertRaises(EzeeError) as error:
                                app.batch(invalid_batch(), dry_run=dry_run)
                            self.assertEqual(error.exception.code, "face_not_found")
                            self.assertEqual(app.inspect(), untouched)
                            self.assertEqual(app.command_log(), journal)
                            self.assertEqual(output.read_bytes(), saved_bytes)
                        app.redo()
                        self.assertEqual(app.inspect()["digest"], after["digest"])
                        self.assertEqual(app.object(TARGET), edited)
                        app.save(output)
                        expected, journal = app.inspect(), app.command_log()
                        self.assertEqual([entry["operation"]["type"] for entry in journal["entries"]],
                                         ["execute", "undo", "redo"])

                    with Client(BINARY, project=output) as opened:
                        self.assertEqual(opened.inspect(), expected)
                        self.assertEqual(opened.object(TARGET), edited)
                    base = folder / (transport + "-base.ezee")
                    base.write_text(json.dumps(journal["base"]), encoding="utf-8")
                    replay_session = (Client(BINARY, project=base) if transport == "python"
                                      else McpClient(self, base))
                    with replay_session as replayed:
                        initial, initial_log = replayed.inspect(), replayed.command_log()
                        prediction = replayed.replay_command_log(journal, dry_run=True)
                        self.assertEqual(prediction["predicted_digest"], expected["digest"])
                        self.assertEqual(replayed.inspect(), initial)
                        self.assertEqual(replayed.command_log(), initial_log)
                        replayed.replay_command_log(journal)
                        self.assertEqual(replayed.inspect(), expected)
                        self.assertEqual(replayed.object(TARGET), edited)
                    log_path = folder / (transport + "-journal.json")
                    log_path.write_text(json.dumps(journal), encoding="utf-8")
                    cli_output = folder / (transport + "-cli-replayed.ezee")
                    dry_replay = json.loads(cli("replay", log_path, cli_output, "--dry-run").stdout)
                    self.assertTrue(dry_replay["dry_run"])
                    self.assertFalse(cli_output.exists())
                    cli("replay", log_path, cli_output)
                    self.assertEqual(json.loads(cli("inspect", cli_output).stdout), expected)

    def test_python_and_mcp_invalid_inputs_and_stale_writes_preserve_all_state(self):
        invalid = [
            {"command": "scene.select_objects", "args": {
                "object_ids": [TARGET, TARGET], "operation": "replace"}},
            {"command": "scene.select_objects", "args": {
                "object_ids": [PEER], "operation": "replace", "active_object": TARGET}},
            {"command": "scene.select_objects", "args": {
                "object_ids": [99999], "operation": "add"}},
            {"command": "scene.select_objects", "args": {
                "object_ids": [TARGET], "operation": "toggle"}},
            {"command": "mesh.uv_pack_grid", "args": {
                "object_id": TARGET, "face_ids": [9, 9]}},
            {"command": "mesh.uv_pack_grid", "args": {
                "object_id": TARGET, "face_ids": [12]}},
            {"command": "mesh.uv_pack_grid", "args": {
                "object_id": TARGET, "padding": 0.5}},
            {"command": "mesh.uv_pack_grid", "args": {
                "object_id": TARGET, "padding": -0.1}},
            {"command": "mesh.uv_pack_grid", "args": {"object_id": PEER}},
        ]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "source.ezee"
            fixture(path)
            for transport in ("python", "mcp"):
                with self.subTest(transport=transport):
                    session = Client(BINARY, project=path) if transport == "python" else McpClient(self, path)
                    with session as app:
                        before, journal = app.inspect(), app.command_log()
                        for command in invalid:
                            for dry_run in (False, True):
                                with self.subTest(command=command, dry_run=dry_run):
                                    with self.assertRaises(EzeeError):
                                        app.batch([command], dry_run=dry_run)
                                    self.assertEqual(app.inspect(), before)
                                    self.assertEqual(app.command_log(), journal)
                        for commands in ([batch()[0]], [batch()[1]]):
                            args = {"project_id": before["project_id"],
                                    "expected_revision": before["revision"] - 1, "commands": commands}
                            with self.assertRaises(EzeeError) as error:
                                if transport == "python":
                                    app.request("command.execute", args)
                                else:
                                    app.call("ezee_execute", args)
                            self.assertEqual(error.exception.code, "revision_conflict")
                            self.assertEqual(app.inspect(), before)
                            self.assertEqual(app.command_log(), journal)

    def test_cli_failures_preserve_project_and_backup_bytes(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            path = folder / "source.ezee"
            fixture(path)
            backup = path.with_suffix(".ezee.bak")
            shutil.copyfile(path, backup)
            before, backup_before = path.read_bytes(), backup.read_bytes()
            commands = folder / "invalid.json"
            commands.write_text(json.dumps(invalid_batch()), encoding="utf-8")
            for extra in ((), ("--dry-run",)):
                result = cli("run", path, commands, *extra, check=False)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(json.loads(result.stderr)["code"], "face_not_found")
                self.assertEqual(path.read_bytes(), before)
                self.assertEqual(backup.read_bytes(), backup_before)


if __name__ == "__main__":
    unittest.main()
