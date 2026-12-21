"""Journal contracts across the actual Rust process, CLI, and MCP subprocess."""
import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from jsonschema import Draft7Validator
from ezee import Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" /
                       ("ezee.exe" if os.name == "nt" else "ezee")))


class CommandLogTests(unittest.TestCase):
    def test_sdk_export_replay_dry_run_guards_and_save_reopen(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as source:
            base = Path(folder) / "base.ezee"
            artifact = Path(folder) / "session.json"
            saved = Path(folder) / "replayed.ezee"
            source.save(base)
            obj = source.create_cube("Journal")
            source.extrude(obj, [10], .3)
            retired_cap = source.inspect()["selection"]["faces"][0]
            source.undo()
            source.redo()
            source.undo()
            source.extrude(obj, [10], .2)
            self.assertGreater(source.inspect()["selection"]["faces"][0], retired_cap)
            source.batch([
                {"command": "scene.rename", "args": {"object_id": obj, "name": "Final"}},
                {"command": "scene.duplicate", "args": {"object_id": obj}},
            ])
            source.undo()
            journal = source.command_log()
            self.assertEqual(journal["entries"][0]["origin"],
                             {"client": "python", "action": "scene.create_cube"})
            self.assertEqual([e["operation"]["type"] for e in journal["entries"]],
                             ["execute", "execute", "undo", "redo", "undo", "execute", "execute", "undo"])
            schema = source.request("protocol.describe")["command_log_schema"]
            Draft7Validator.check_schema(schema)
            Draft7Validator(schema).validate(journal)
            source.save_command_log(artifact)
            self.assertEqual(json.loads(artifact.read_text()), journal)
            with self.assertRaises(EzeeError):
                source.save_command_log(artifact)
            with Client(BINARY, project=base) as target:
                before = target.inspect()
                preview = target.replay_command_log(journal, dry_run=True)
                self.assertEqual(target.revision, before["revision"])
                self.assertEqual(target.inspect(), before)
                self.assertEqual(preview["predicted_digest"], source.inspect()["digest"])
                corrupt = copy.deepcopy(journal)
                corrupt["entries"][-1]["state_after"] = "bad"
                with self.assertRaises(EzeeError) as failed:
                    target.replay_command_log(corrupt)
                self.assertEqual(failed.exception.code, "command_log")
                self.assertEqual(target.inspect(), before)
                guard = {"project_id": target.project_id, "expected_revision": 999, "log": journal}
                with self.assertRaises(EzeeError) as stale:
                    target.request("command.log.replay", guard)
                self.assertEqual(stale.exception.code, "revision_conflict")
                target.replay_command_log(journal)
                self.assertEqual(target.inspect(), source.inspect())
                target.redo()
                source.redo()
                self.assertEqual(target.inspect(), source.inspect())
                target.save(saved)
            with Client(BINARY, project=saved) as reopened:
                self.assertEqual(reopened.inspect(), source.inspect())
                self.assertEqual(reopened.command_log()["entries"], [])

    def test_cli_reconstructs_embedded_base_accepts_stdin_and_preserves_existing_files(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as source:
            log_path = Path(folder) / "journal.json"
            output = Path(folder) / "replay.ezee"
            source.create_cube("CLI log")
            source.add_bevel(1, .08, segments=3)
            source.save_command_log(log_path)
            preview = subprocess.run([BINARY, "replay", str(log_path), str(output), "--dry-run"],
                                     check=True, capture_output=True, text=True)
            self.assertTrue(json.loads(preview.stdout)["dry_run"])
            self.assertFalse(output.exists())
            subprocess.run([BINARY, "replay", "-", str(output)], input=log_path.read_text(),
                           check=True, capture_output=True, text=True)
            with Client(BINARY, project=output) as result:
                self.assertEqual(result.inspect(), source.inspect())
            original = output.read_bytes()
            refused = subprocess.run([BINARY, "replay", str(log_path), str(output)],
                                     capture_output=True, text=True)
            self.assertNotEqual(refused.returncode, 0)
            self.assertEqual(output.read_bytes(), original)
            self.assertFalse(output.with_suffix(".ezee.bak").exists())
            bad = source.command_log()
            bad["final_digest"] = "changed"
            failed = subprocess.run([BINARY, "replay", "-", str(output)], input=json.dumps(bad),
                                    capture_output=True, text=True)
            self.assertNotEqual(failed.returncode, 0)
            self.assertEqual(json.loads(failed.stderr)["code"], "command_log")
            self.assertEqual(output.read_bytes(), original)

    def test_real_mcp_process_discovers_exports_and_replays_journal_contracts(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder) / "base.ezee"
            artifact = Path(folder) / "mcp-session.json"
            with Client(BINARY) as source:
                source.create_cube("MCP base")
                source.save(base)
            process = subprocess.Popen([sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                                        "--project", str(base)], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                       text=True, encoding="utf-8")
            counter = 0

            def request(method, params=None):
                nonlocal counter
                counter += 1
                process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": counter,
                                                "method": method, "params": params or {}}) + "\n")
                process.stdin.flush()
                response = json.loads(process.stdout.readline())
                self.assertNotIn("error", response)
                return response["result"]

            def call(name, arguments=None):
                response = request("tools/call", {"name": name, "arguments": arguments or {}})
                self.assertFalse(response["isError"], response)
                return response["structuredContent"]

            try:
                request("initialize", {})
                tools = {tool["name"]: tool for tool in request("tools/list")["tools"]}
                for tool in tools.values():
                    Draft7Validator.check_schema(tool["inputSchema"])
                self.assertTrue(tools["ezee_command_log"]["annotations"]["readOnlyHint"])
                state = call("ezee_inspect")
                guard = {"project_id": state["project_id"], "expected_revision": state["revision"]}
                changed = call("ezee_execute", {**guard, "commands": [
                    {"command": "scene.rename", "args": {"object_id": 1, "name": "MCP journal"}}]})
                journal = call("ezee_command_log")
                self.assertEqual(journal["entries"][0]["origin"], {"client": "mcp", "action": "ezee_execute"})
                guard["expected_revision"] = changed["revision"]
                call("ezee_command_log_save", {**guard, "path": str(artifact)})
                self.assertEqual(json.loads(artifact.read_text()), journal)
                opened = call("ezee_open", {**guard, "path": str(base)})
                guard["expected_revision"] = opened["revision"]
                arguments = {**guard, "log": journal, "dry_run": True}
                Draft7Validator(tools["ezee_command_log_replay"]["inputSchema"]).validate(arguments)
                preview = call("ezee_command_log_replay", arguments)
                self.assertEqual(preview["revision"], opened["revision"])
                arguments["dry_run"] = False
                replayed = call("ezee_command_log_replay", arguments)
                self.assertEqual(replayed["digest"], journal["final_digest"])
                self.assertEqual(call("ezee_inspect")["objects"][0]["name"], "MCP journal")
            finally:
                process.stdin.close()
                process.wait(timeout=10)
                errors = process.stderr.read()
                process.stdout.close()
                process.stderr.close()
                self.assertEqual(process.returncode, 0, errors)


if __name__ == "__main__":
    unittest.main()
