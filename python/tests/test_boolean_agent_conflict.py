"""Normalized Boolean journal and human/agent guard evidence."""
from __future__ import annotations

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
BINARY = os.environ.get(
    "EZEE_BINARY",
    str(ROOT / "target" / "debug" / ("ezee.exe" if os.name == "nt" else "ezee")),
)
NATIVE_BINARY = os.environ.get(
    "EZEE_APP_BINARY",
    str(ROOT / "target" / "release" / ("ezee-app.exe" if os.name == "nt" else "ezee-app")),
)


def boolean_command(target_object_id: int, operand_object_id: int) -> dict:
    return {
        "command": "mesh.boolean_union_disjoint",
        "args": {
            "target_object_id": target_object_id,
            "operand_object_id": operand_object_id,
        },
    }


def create_pair(app: Client) -> tuple[int, int]:
    target = int(app.create_cube("Boolean target"))
    operand = int(app.create_cube("Boolean operand"))
    app.transform_components(
        operand,
        {"vertices": list(range(1, 9))},
        {
            "translation": [3.0, 0.0, 0.0],
            "rotation_degrees": [0.0, 0.0, 0.0],
            "scale": [1.0, 1.0, 1.0],
        },
    )
    return target, operand


class BooleanAgentConflictTests(unittest.TestCase):
    def test_normalized_boolean_journal_cli_and_mcp_replay_contract(self) -> None:
        """One fixture compares dry-run, rejection, replay, and final digests."""
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as source:
            root = Path(folder)
            base = root / "boolean-base.ezee"
            journal_path = root / "boolean-command-log.json"
            replayed_path = root / "boolean-replayed.ezee"
            source.save(base)

            target, operand = create_pair(source)
            command = boolean_command(target, operand)
            initial = source.inspect()
            initial_log = source.command_log()

            dry = source.batch([command], dry_run=True)
            self.assertTrue(dry["dry_run"])
            self.assertEqual(dry["results"][0]["result"], "BooleanUnionApplied")
            self.assertEqual(source.inspect(), initial)
            self.assertEqual(source.command_log(), initial_log)

            # A rejected malformed request and a stale optimistic write both
            # preserve content, state, and journal bytes.
            malformed = {
                "command": "mesh.boolean_union_disjoint",
                "args": {
                    "target_object_id": target,
                    "operand_object_id": operand,
                    "unknown": True,
                },
            }
            with self.assertRaises(EzeeError) as malformed_error:
                source.request(
                    "command.execute",
                    {
                        "project_id": initial["project_id"],
                        "expected_revision": initial["revision"],
                        "commands": [malformed],
                    },
                )
            self.assertEqual(malformed_error.exception.code, "invalid_json")
            self.assertEqual(source.inspect(), initial)
            self.assertEqual(source.command_log(), initial_log)

            source.command("scene.rename", object_id=target, name="Owner commit")
            owner_state = source.inspect()
            owner_log = source.command_log()
            with self.assertRaises(EzeeError) as stale:
                source.request(
                    "command.execute",
                    {
                        "project_id": initial["project_id"],
                        "expected_revision": initial["revision"],
                        "commands": [command],
                    },
                )
            self.assertEqual(stale.exception.code, "revision_conflict")
            self.assertEqual(source.inspect(), owner_state)
            self.assertEqual(source.command_log(), owner_log)

            committed = source.batch([command])
            final_state = source.inspect()
            final_log = source.command_log()
            self.assertEqual(committed["results"][0]["result"], "BooleanUnionApplied")
            self.assertEqual(final_state["object_count"], 1)
            self.assertEqual(final_log["final_digest"], final_state["digest"])
            source.save_command_log(journal_path)
            self.assertEqual(json.loads(journal_path.read_text()), final_log)

            # The CLI reconstructs the embedded exact base and must produce
            # the same content and state result as the source session.
            cli = subprocess.run(
                [BINARY, "replay", str(journal_path), str(replayed_path)],
                capture_output=True,
                text=True,
                check=True,
                timeout=30,
            )
            cli_result = json.loads(cli.stdout)
            self.assertEqual(cli_result["digest"], final_state["digest"])
            with Client(BINARY, project=replayed_path) as replayed:
                self.assertEqual(replayed.inspect()["digest"], final_state["digest"])
                self.assertEqual(replayed.inspect()["object_count"], 1)

            # MCP replays the same journal from the same embedded base. Its
            # dry-run must leave the target unchanged before the commit path.
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                    "name": "ezee_command_log_replay", "arguments": {
                        "project_id": initial["project_id"],
                        "expected_revision": 0,
                        "log": final_log,
                        "dry_run": True,
                    }}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                    "name": "ezee_inspect", "arguments": {}}},
                {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
                    "name": "ezee_command_log_replay", "arguments": {
                        "project_id": initial["project_id"],
                        "expected_revision": 0,
                        "log": final_log,
                        "dry_run": False,
                    }}},
            ]
            mcp = subprocess.run(
                [sys.executable, "-m", "ezee.mcp", "--binary", BINARY,
                 "--project", str(base)],
                input="".join(json.dumps(request) + "\n" for request in requests),
                capture_output=True,
                text=True,
                check=True,
                timeout=30,
                env={**os.environ, "PYTHONPATH": str(ROOT / "python")},
            )
            responses = [json.loads(line)["result"] for line in mcp.stdout.splitlines()]
            self.assertFalse(responses[1]["isError"])
            self.assertFalse(responses[2]["isError"])
            self.assertEqual(responses[2]["structuredContent"]["revision"], 0)
            self.assertEqual(responses[2]["structuredContent"]["predicted_digest"], final_state["digest"])
            self.assertEqual(responses[3]["structuredContent"]["object_count"], 0)
            self.assertFalse(responses[4]["isError"])
            self.assertEqual(responses[4]["structuredContent"]["digest"], final_state["digest"])

    @unittest.skipUnless(
        os.environ.get("EZEE_NATIVE_TESTS") == "1",
        "requires native GPU bridge opt-in",
    )
    def test_real_bridge_boolean_write_is_ui_busy_and_dry_run_is_read_only(self) -> None:
        """Exercise a real native draft while Python and MCP submit Boolean work."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            bridge = root / "agent.json"
            capture = root / "boolean-conflict.png"
            log_path = root / "native.log"
            with log_path.open("w+", encoding="utf-8") as log:
                process = subprocess.Popen(
                    [NATIVE_BINARY, "--agent-bridge", str(bridge), "--smoke", str(capture),
                     "--smoke-agent-bridge"],
                    stdout=log,
                    stderr=log,
                )
                try:
                    deadline = time.monotonic() + 30.0
                    while not bridge.exists():
                        if process.poll() is not None or time.monotonic() > deadline:
                            log.flush()
                            self.fail("native bridge did not start")
                        time.sleep(0.05)

                    with Client(bridge=bridge) as owner, Client(bridge=bridge) as agent:
                        target = int(owner.create_cube("Human target"))
                        operand = int(owner.create_cube("Human operand"))
                        owner.transform_components(
                            operand,
                            {"vertices": list(range(1, 9))},
                            {
                                "translation": [3.0, 0.0, 0.0],
                                "rotation_degrees": [0.0, 0.0, 0.0],
                                "scale": [1.0, 1.0, 1.0],
                            },
                        )
                        owner.command("scene.select_object", id=target)
                        owner.command("mesh.select_faces", object_id=target, face_ids=[10])
                        owner.actions.ui_face_mode()
                        owner.actions.ui_extrude()
                        drafted = owner.inspect()
                        self.assertTrue(drafted["editor"]["pending_drafts"])
                        command = boolean_command(target, operand)
                        # The native bridge keeps a per-client optimistic
                        # revision cache.  Human-side UI actions advance the
                        # document revision, so refresh the agent client
                        # before submitting its guarded request.
                        state = agent.inspect()
                        self.assertTrue(state["editor"]["pending_drafts"])
                        self.assertEqual(state["digest"], drafted["digest"])
                        before_digest = state["digest"]

                        with self.assertRaises(EzeeError) as blocked:
                            agent.batch([command])
                        self.assertEqual(blocked.exception.code, "ui_busy")
                        dry = agent.batch([command], dry_run=True)
                        self.assertTrue(dry["dry_run"])
                        self.assertEqual(dry["results"][0]["result"], "BooleanUnionApplied")
                        self.assertEqual(agent.inspect()["digest"], before_digest)
                        self.assertTrue(agent.inspect()["editor"]["pending_drafts"])

                        box_command = {
                            "command": "mesh.boolean_boxes",
                            "args": {"target_object_id": target, "operand_object_id": operand,
                                     "operation": "union"},
                        }
                        with self.assertRaises(EzeeError) as box_blocked:
                            agent.batch([box_command])
                        self.assertEqual(box_blocked.exception.code, "ui_busy")
                        box_dry = agent.batch([box_command], dry_run=True)
                        self.assertEqual(box_dry["results"][0]["result"], "BooleanBoxesApplied")
                        self.assertEqual(agent.inspect()["digest"], before_digest)
                        self.assertTrue(agent.inspect()["editor"]["pending_drafts"])

                        # Send the same guarded calls through the real MCP
                        # adapter attached to this native document.
                        state = agent.inspect()
                        requests = [
                            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                            {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                                "name": "ezee_execute", "arguments": {
                                    "project_id": state["project_id"],
                                    "expected_revision": state["revision"],
                                    "commands": [command],
                                }}},
                            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                                "name": "ezee_execute", "arguments": {
                                    "project_id": state["project_id"],
                                    "expected_revision": state["revision"],
                                    "commands": [command],
                                    "dry_run": True,
                                }}},
                            {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
                                "name": "ezee_inspect", "arguments": {}}},
                            {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
                                "name": "ezee_execute", "arguments": {
                                    "project_id": state["project_id"], "expected_revision": state["revision"],
                                    "commands": [box_command]}}},
                            {"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {
                                "name": "ezee_execute", "arguments": {
                                    "project_id": state["project_id"], "expected_revision": state["revision"],
                                    "commands": [box_command], "dry_run": True}}},
                        ]
                        mcp = subprocess.run(
                            [sys.executable, "-m", "ezee.mcp", "--bridge", str(bridge)],
                            input="".join(json.dumps(request) + "\n" for request in requests),
                            capture_output=True,
                            text=True,
                            check=True,
                            timeout=30,
                            env={**os.environ, "PYTHONPATH": str(ROOT / "python")},
                        )
                        responses = [json.loads(line)["result"] for line in mcp.stdout.splitlines()]
                        self.assertTrue(responses[1]["isError"])
                        self.assertEqual(responses[1]["structuredContent"]["error"]["code"], "ui_busy")
                        self.assertFalse(responses[2]["isError"])
                        self.assertTrue(responses[2]["structuredContent"]["dry_run"])
                        self.assertEqual(responses[3]["structuredContent"]["digest"], before_digest)
                        self.assertTrue(responses[3]["structuredContent"]["editor"]["pending_drafts"])
                        self.assertTrue(responses[4]["isError"])
                        self.assertEqual(responses[4]["structuredContent"]["error"]["code"], "ui_busy")
                        self.assertFalse(responses[5]["isError"])
                        self.assertEqual(responses[5]["structuredContent"]["results"][0]["result"], "BooleanBoxesApplied")
                        self.assertEqual(agent.inspect()["digest"], before_digest)
                        self.assertTrue(agent.inspect()["editor"]["pending_drafts"])
                finally:
                    if process.poll() is None:
                        process.terminate()
                    try:
                        process.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()


if __name__ == "__main__":
    unittest.main()
