"""Cross-surface parity checks for the conservative disjoint Boolean command."""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from ezee import AsyncClient, Client, EzeeError
from ezee.mcp import Server


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get(
    "EZEE_BINARY",
    str(ROOT / "target" / "debug" / ("ezee.exe" if os.name == "nt" else "ezee")),
)


def boolean_command(target_object_id: int, operand_object_id: int) -> dict:
    return {
        "command": "mesh.boolean_union_disjoint",
        "args": {
            "target_object_id": target_object_id,
            "operand_object_id": operand_object_id,
        },
    }


def make_separated_pair(app: Client) -> tuple[int, int]:
    """Create two identity-transform cubes with disjoint source-space bounds."""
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


class BooleanApiParityTests(unittest.TestCase):
    def test_boolean_preview_contract_is_metadata_only(self) -> None:
        with Client(BINARY) as app:
            before = app.inspect()
            contract = app.boolean_preview_contract()
            after = app.inspect()
            self.assertEqual(contract["name"], "general_boolean_preview")
            self.assertEqual(contract["contract_version"], 2)
            self.assertEqual(contract["status"], "diagnostic_only")
            self.assertTrue(contract["read_only"])
            self.assertEqual(contract["operations"], ["union", "intersection", "difference"])
            self.assertEqual(contract["targets"], ["source", "viewport", "render"])
            self.assertEqual(
                contract["qualification"],
                {
                    "qualified": False,
                    "output_geometry_qualified": False,
                    "propagated_error_certified": False,
                },
            )
            self.assertEqual(
                contract["required_gates"],
                [
                    "propagated_error_certified",
                    "output_geometry_qualified",
                    "scene_dependency_graph_qualified",
                    "transactional_apply",
                ],
            )
            self.assertTrue(contract["capabilities"]["preview"]["available"])
            self.assertTrue(contract["capabilities"]["preview"]["read_only"])
            self.assertFalse(contract["capabilities"]["modifier"]["available"])
            self.assertFalse(contract["capabilities"]["apply"]["available"])
            self.assertEqual(
                contract["dependency_identity"]["kind"],
                "canonical_transitive_closure",
            )
            self.assertFalse(contract["modifier_schema"]["available"])
            self.assertIn("candidate_mesh_digest", contract["apply_plan"]["guard_fields"])
            self.assertTrue(all(value is False for value in contract["effects"].values()))
            self.assertEqual(before, after)

    def test_read_only_general_boolean_preview_reports_guard_without_publication(self) -> None:
        with Client(BINARY) as app:
            target, operand = make_separated_pair(app)
            before = app.inspect()
            preview = app.boolean_preview(
                target, operand, operation="difference", target="source"
            )
            after = app.inspect()
            self.assertEqual(preview["status"], "diagnostic_only")
            self.assertEqual(preview["operation"], "difference")
            self.assertTrue(preview["stable"])
            self.assertFalse(preview["qualified"])
            self.assertFalse(preview["output_geometry_qualified"])
            self.assertFalse(preview["propagated_error_certified"])
            self.assertEqual(preview["scene"]["revision_before"], before["revision"])
            self.assertEqual(preview["scene"]["revision_after"], after["revision"])
            self.assertEqual(before, after)

    def test_boolean_apply_preflight_is_dry_run_only_and_preserves_scene(self) -> None:
        with Client(BINARY) as app:
            target, operand = make_separated_pair(app)
            before = app.inspect()
            report = app.boolean_apply_preflight(
                target,
                operand,
                operation="difference",
                target="source",
                expected_revision=before["revision"],
                expected_digest=before["digest"],
            )
            after = app.inspect()
            self.assertEqual(report["name"], "general_boolean_apply_preflight")
            self.assertEqual(report["status"], "unavailable")
            self.assertTrue(report["diagnostic_only"])
            self.assertTrue(report["dry_run"])
            self.assertFalse(report["can_apply"])
            self.assertTrue(report["stable"])
            self.assertEqual(report["operation"], "difference")
            self.assertTrue(all(not gate["satisfied"] for gate in report["gates"].values()))
            self.assertTrue(report["mutation_guards"]["revision"]["satisfied"])
            self.assertTrue(report["mutation_guards"]["digest"]["satisfied"])
            self.assertFalse(report["mutation_guards"]["allocator_watermark"]["satisfied"])
            self.assertFalse(report["mutation_guards"]["history"]["satisfied"])
            self.assertTrue(all(
                not guard["satisfied"] for guard in report["candidate_guards"].values()
            ))
            self.assertIn("output_audit_digest", report["candidate_guards"])
            self.assertTrue(all(value is False for value in report["effects"].values()))
            self.assertEqual(before, after)

            with self.assertRaises(ValueError):
                app.boolean_apply_preflight(target, operand, dry_run=False)
            stale = app.boolean_apply_preflight(
                target, operand, expected_revision=before["revision"] + 1
            )
            self.assertEqual(stale["reason"], "revision_guard_mismatch")
            self.assertFalse(stale["stable"])
            self.assertEqual(before, app.inspect())

    def test_general_boolean_preview_rejects_mutating_or_invalid_requests_locally(self) -> None:
        with Client(BINARY) as app:
            target, _ = make_separated_pair(app)
            with self.assertRaises(ValueError):
                app.boolean_preview(target, target)
            with self.assertRaises(ValueError):
                app.boolean_preview(target, target + 1, operation="xor")
            with self.assertRaises(ValueError):
                app.boolean_preview(target, target + 1, target="evaluated")

    def test_sync_typed_dry_run_commit_undo_redo_and_reopen(self) -> None:
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            target, operand = make_separated_pair(app)
            command = boolean_command(target, operand)
            before = app.inspect()

            preview = app.batch([command], dry_run=True)
            self.assertTrue(preview["dry_run"])
            self.assertEqual(preview["revision"], before["revision"])
            self.assertEqual(app.inspect(), before)
            self.assertEqual(
                preview["results"][0]["result"], "BooleanUnionApplied"
            )
            self.assertEqual(preview["changed_ids"], [target, operand])

            # The generated typed helper and the raw command envelope must
            # produce the same result data and lifecycle semantics.
            applied_data = app.commands.mesh_boolean_union_disjoint(
                target_object_id=target, operand_object_id=operand
            )
            self.assertEqual(applied_data, preview["results"][0]["data"])
            committed = app.inspect()
            self.assertEqual(committed["revision"], before["revision"] + 1)
            self.assertEqual(committed["object_count"], 1)
            self.assertEqual(committed["objects"][0]["id"], target)
            self.assertEqual(committed["objects"][0]["mesh"]["vertices"], 16)
            self.assertEqual(committed["objects"][0]["mesh"]["faces"], 12)
            self.assertEqual(committed["objects"][0]["mesh"]["boundary_edges"], 0)
            digest = committed["digest"]

            app.undo()
            self.assertEqual(app.inspect()["object_count"], 2)
            app.redo()
            self.assertEqual(app.inspect()["digest"], digest)

            path = Path(folder) / "boolean.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(reopened.inspect()["object_count"], 1)

    def test_stale_revision_and_malformed_boolean_inputs_are_atomic(self) -> None:
        with Client(BINARY) as app:
            target, operand = make_separated_pair(app)
            command = boolean_command(target, operand)
            initial = app.inspect()

            # A different committed write makes the original optimistic guard
            # stale. The Boolean request must not consume IDs or alter content.
            app.command("scene.rename", object_id=target, name="Owner edit")
            owner_state = app.inspect()
            with self.assertRaises(EzeeError) as stale:
                app.request(
                    "command.execute",
                    {
                        "project_id": initial["project_id"],
                        "expected_revision": initial["revision"],
                        "commands": [command],
                    },
                )
            self.assertEqual(stale.exception.code, "revision_conflict")
            self.assertEqual(app.inspect(), owner_state)

            def assert_rejected(payload: dict, code: str) -> None:
                before = app.inspect()
                with self.assertRaises(EzeeError) as rejected:
                    app.request(
                        "command.execute",
                        {
                            "project_id": before["project_id"],
                            "expected_revision": before["revision"],
                            "commands": [payload],
                        },
                    )
                self.assertEqual(rejected.exception.code, code)
                self.assertEqual(app.inspect(), before)

            assert_rejected(
                {
                    "command": "mesh.boolean_union_disjoint",
                    "args": {
                        "target_object_id": target,
                        "operand_object_id": operand,
                        "unexpected": True,
                    },
                },
                "invalid_json",
            )
            assert_rejected(
                {
                    "command": "mesh.boolean_union_disjoint",
                    "args": {"target_object_id": target},
                },
                "invalid_json",
            )
            assert_rejected(
                {
                    "command": "mesh.boolean_union_disjoint",
                    "args": {
                        "target_object_id": target,
                        "operand_object_id": target,
                    },
                },
                "invalid_argument",
            )

    def test_cli_python_and_mcp_match_boolean_result_and_dry_run(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "source.ezee"
            cli_dry = root / "cli-dry.ezee"
            cli_commit = root / "cli-commit.ezee"
            commands_path = root / "commands.json"

            with Client(BINARY) as app:
                target, operand = make_separated_pair(app)
                command = boolean_command(target, operand)
                app.save(source)
                before = app.inspect()
                python_dry = app.batch([command], dry_run=True)
                self.assertEqual(app.inspect(), before)
                python_commit = app.batch([command])
                expected_digest = python_commit["digest"]
                expected_results = python_commit["results"]

            commands_path.write_text(json.dumps([command]), encoding="utf-8")
            shutil.copyfile(source, cli_dry)
            dry = subprocess.run(
                [BINARY, "run", str(cli_dry), str(commands_path), "--dry-run"],
                capture_output=True,
                text=True,
                check=True,
                timeout=30,
            )
            cli_dry_result = json.loads(dry.stdout)
            self.assertTrue(cli_dry_result["dry_run"])
            self.assertEqual(cli_dry_result["digest"], python_dry["digest"])
            self.assertEqual(cli_dry_result["results"], python_dry["results"])
            with Client(BINARY, project=cli_dry) as unchanged:
                self.assertEqual(unchanged.inspect(), before)

            shutil.copyfile(source, cli_commit)
            committed = subprocess.run(
                [BINARY, "run", str(cli_commit), str(commands_path)],
                capture_output=True,
                text=True,
                check=True,
                timeout=30,
            )
            cli_result = json.loads(committed.stdout)
            self.assertEqual(cli_result["digest"], expected_digest)
            self.assertEqual(cli_result["results"], expected_results)

            malformed_path = root / "malformed.json"
            malformed_path.write_text(
                json.dumps([{
                    "command": "mesh.boolean_union_disjoint",
                    "args": {
                        "target_object_id": target,
                        "operand_object_id": operand,
                        "unexpected": True,
                    },
                }]),
                encoding="utf-8",
            )
            malformed_cli = subprocess.run(
                [BINARY, "run", str(cli_commit), str(malformed_path)],
                capture_output=True,
                text=True,
                timeout=30,
            )
            self.assertNotEqual(malformed_cli.returncode, 0)
            self.assertEqual(json.loads(malformed_cli.stderr)["code"], "invalid_json")
            with Client(BINARY, project=cli_commit) as unchanged:
                self.assertEqual(unchanged.inspect()["digest"], expected_digest)

            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {
                        "name": "ezee_execute",
                        "arguments": {
                            "project_id": before["project_id"],
                            "expected_revision": before["revision"],
                            "commands": [command],
                            "dry_run": True,
                        },
                    },
                },
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {"name": "ezee_inspect", "arguments": {}},
                },
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {
                        "name": "ezee_execute",
                        "arguments": {
                            "project_id": before["project_id"],
                            "expected_revision": before["revision"],
                            "commands": [command],
                        },
                    },
                },
                {
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "tools/call",
                    "params": {
                        "name": "ezee_execute",
                        "arguments": {
                            "project_id": before["project_id"],
                            "expected_revision": before["revision"],
                            "commands": [command],
                        },
                    },
                },
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "tools/call",
                    "params": {
                        "name": "ezee_execute",
                        "arguments": {
                            "project_id": before["project_id"],
                            "expected_revision": before["revision"] + 1,
                            "commands": [{
                                "command": "mesh.boolean_union_disjoint",
                                "args": {
                                    "target_object_id": target,
                                    "operand_object_id": operand,
                                    "unexpected": True,
                                },
                            }],
                        },
                    },
                },
            ]
            mcp = subprocess.run(
                [os.environ.get("PYTHON", "python"), "-m", "ezee.mcp", "--binary", BINARY,
                 "--project", str(source)],
                input="".join(json.dumps(request) + "\n" for request in requests),
                capture_output=True,
                text=True,
                check=True,
                timeout=30,
                env={**os.environ, "PYTHONPATH": str(ROOT / "python")},
            )
            responses = [json.loads(line)["result"] for line in mcp.stdout.splitlines()]
            self.assertFalse(responses[1]["isError"])
            self.assertEqual(
                responses[1]["structuredContent"]["results"], python_dry["results"]
            )
            self.assertEqual(responses[1]["structuredContent"]["digest"], python_dry["digest"])
            self.assertEqual(responses[2]["structuredContent"], before)
            self.assertFalse(responses[3]["isError"])
            self.assertEqual(responses[3]["structuredContent"]["digest"], expected_digest)
            self.assertEqual(responses[3]["structuredContent"]["results"], expected_results)
            self.assertTrue(responses[4]["isError"])
            self.assertEqual(
                responses[4]["structuredContent"]["error"]["code"],
                "revision_conflict",
            )
            self.assertTrue(responses[5]["isError"])
            self.assertEqual(
                responses[5]["structuredContent"]["error"]["code"],
                "invalid_json",
            )

    def test_python_and_mcp_preserve_ui_busy_error_contract(self) -> None:
        """The native bridge guard is surfaced identically by sync Python/MCP.

        Native UI input is an opt-in acceptance lane. This test isolates the
        transport contract by injecting the bridge's documented structured
        error at the client boundary, so it remains deterministic in headless
        CI while the live-editor test proves the real draft guard separately.
        """
        with Client(BINARY) as app:
            target, operand = make_separated_pair(app)
            state = app.inspect()
            command = boolean_command(target, operand)
            server = Server(app)
            original_request = app.request

            def guarded_request(method: str, params: dict | None = None):
                if method == "command.execute":
                    raise EzeeError(
                        "ui_busy",
                        "Apply or reset pending UI drafts and resolve document dialogs before agent writes.",
                    )
                return original_request(method, params)

            with patch.object(app, "request", side_effect=guarded_request):
                with self.assertRaises(EzeeError) as python_error:
                    app.batch([command])
                self.assertEqual(python_error.exception.code, "ui_busy")
                self.assertEqual(app.inspect(), state)

                response = server.handle(
                    {
                        "jsonrpc": "2.0",
                        "id": 1,
                        "method": "tools/call",
                        "params": {
                            "name": "ezee_execute",
                            "arguments": {
                                "project_id": state["project_id"],
                                "expected_revision": state["revision"],
                                "commands": [command],
                            },
                        },
                    }
                )["result"]
                self.assertTrue(response["isError"])
                self.assertEqual(response["structuredContent"]["error"]["code"], "ui_busy")
                self.assertEqual(app.inspect(), state)


class AsyncBooleanApiParityTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_typed_boolean_matches_sync_batch_result(self) -> None:
        async with AsyncClient(binary=BINARY) as app:
            target = await app.create_cube("Async Boolean target")
            operand = await app.create_cube("Async Boolean operand")
            await app.command(
                "mesh.transform_components",
                object_id=int(operand),
                targets={"vertices": list(range(1, 9))},
                transform={
                    "translation": [3.0, 0.0, 0.0],
                    "rotation_degrees": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.0, 1.0],
                },
            )
            command = boolean_command(int(target), int(operand))
            before = await app.inspect()
            preview = await app.batch([command], dry_run=True)
            self.assertEqual(await app.inspect(), before)
            applied = await app.commands.mesh_boolean_union_disjoint(
                target_object_id=int(target), operand_object_id=int(operand)
            )
            self.assertEqual(applied, preview["results"][0]["data"])
            self.assertEqual((await app.inspect())["object_count"], 1)


if __name__ == "__main__":
    unittest.main()
