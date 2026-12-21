"""Async SDK integration tests against the real Rust service."""
from __future__ import annotations

import os
from pathlib import Path
import tempfile
import unittest

from ezee import AsyncClient, EzeeError, ReconnectPolicy
from ezee.async_client import AsyncObjectHandle


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target" / "debug" /
    ("ezee.exe" if os.name == "nt" else "ezee")))


class AsyncClientIntegrationTests(unittest.IsolatedAsyncioTestCase):
    async def test_async_boolean_preview_contract_is_metadata_only(self):
        async with AsyncClient(binary=BINARY) as app:
            before = await app.inspect()
            contract = await app.boolean_preview_contract()
            after = await app.inspect()
            self.assertEqual(contract["name"], "general_boolean_preview")
            self.assertEqual(contract["contract_version"], 2)
            self.assertTrue(contract["read_only"])
            self.assertEqual(contract["qualification"]["qualified"], False)
            self.assertEqual(contract["required_gates"][-1], "transactional_apply")
            self.assertEqual(
                contract["dependency_identity"]["kind"],
                "canonical_transitive_closure",
            )
            self.assertFalse(contract["apply_plan"]["available"])
            self.assertFalse(contract["capabilities"]["modifier"]["available"])
            self.assertFalse(contract["capabilities"]["apply"]["available"])
            self.assertTrue(all(value is False for value in contract["effects"].values()))
            self.assertEqual(before, after)

    async def test_async_boolean_preview_is_read_only_and_unqualified(self):
        async with AsyncClient(binary=BINARY) as app:
            left = await app.create_cube("Async Boolean left")
            right = await app.create_cube("Async Boolean right")
            before = await app.inspect()
            preview = await app.boolean_preview(
                left, right, operation="difference", target="source"
            )
            after = await app.inspect()
            self.assertEqual(preview["status"], "diagnostic_only")
            self.assertEqual(preview["operation"], "difference")
            self.assertTrue(preview["stable"])
            self.assertFalse(preview["qualified"])
            self.assertFalse(preview["output_geometry_qualified"])
            self.assertFalse(preview["propagated_error_certified"])
            self.assertEqual(before, after)

    async def test_async_boolean_apply_preflight_is_unavailable_and_read_only(self):
        async with AsyncClient(binary=BINARY) as app:
            left = await app.create_cube("Async Apply preflight left")
            right = await app.create_cube("Async Apply preflight right")
            before = await app.inspect()
            report = await app.boolean_apply_preflight(
                left,
                right,
                operation="intersection",
                expected_revision=before["revision"],
                expected_digest=before["digest"],
            )
            after = await app.inspect()
            self.assertEqual(report["name"], "general_boolean_apply_preflight")
            self.assertEqual(report["status"], "unavailable")
            self.assertTrue(report["diagnostic_only"])
            self.assertTrue(report["dry_run"])
            self.assertFalse(report["can_apply"])
            self.assertTrue(report["stable"])
            self.assertEqual(report["operation"], "intersection")
            self.assertTrue(all(not gate["satisfied"] for gate in report["gates"].values()))
            self.assertTrue(report["mutation_guards"]["revision"]["satisfied"])
            self.assertTrue(report["mutation_guards"]["digest"]["satisfied"])
            self.assertFalse(report["mutation_guards"]["allocator_watermark"]["satisfied"])
            self.assertFalse(report["mutation_guards"]["history"]["satisfied"])
            self.assertTrue(all(
                not guard["satisfied"] for guard in report["candidate_guards"].values()
            ))
            self.assertEqual(before, after)

            with self.assertRaises(ValueError):
                await app.boolean_apply_preflight(left, right, dry_run=False)

    async def test_async_boolean_preview_validates_arguments_before_transport(self):
        async with AsyncClient(binary=BINARY) as app:
            left = await app.create_cube("Async Boolean validation")
            with self.assertRaises(ValueError):
                await app.boolean_preview(left, left)
            with self.assertRaises(ValueError):
                await app.boolean_preview(left, left + 1, operation="xor")
            with self.assertRaises(ValueError):
                await app.boolean_preview(left, left + 1, target="evaluated")

    async def test_async_commands_and_generated_surface_share_one_session(self):
        async with AsyncClient(binary=BINARY) as app:
            self.assertTrue(app.connected)
            generation = app.session_generation
            cube = (await app.commands.scene_create_cube(
                name="Async cube", size=2.0
            ))["id"]
            renamed = await app.command(
                "scene.rename", object_id=cube, name="Async renamed"
            )
            self.assertEqual(renamed["ids"], [cube])
            self.assertEqual((await app.object(cube))["name"], "Async renamed")
            self.assertEqual(app.session_generation, generation)

    async def test_render_job_handle_waits_without_blocking_and_reconnects_saved_project(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / "async-session.ezee"
            image = root / "async-render.png"
            async with AsyncClient(
                binary=BINARY,
                reconnect_policy=ReconnectPolicy(attempts=2, delay=0.001),
            ) as app:
                cube = await app.create_cube("Async render cube")
                await app.save(project)
                job = await app.render_start(
                    image,
                    overwrite=False,
                    settings={
                        "width": 24,
                        "height": 16,
                        "samples": 1,
                        "max_bounces": 1,
                        "seed": 7,
                    },
                )
                status = await job.wait(poll_interval=0.001, timeout=30.0)
                self.assertEqual(status["state"], "completed")
                self.assertTrue(image.is_file())
                self.assertEqual((await app.object(cube))["id"], cube)

                await app.close()
                self.assertFalse(app.connected)
                await app.reconnect(project=project)
                self.assertTrue(app.connected)
                self.assertEqual((await app.inspect())["objects"][0]["id"], cube)

    async def test_async_object_handle_is_integer_compatible_and_live(self):
        async with AsyncClient(binary=BINARY) as app:
            cube = await app.create_cube("Async handle")
            self.assertIsInstance(cube, AsyncObjectHandle)
            self.assertIsInstance(cube, int)
            self.assertEqual((await cube.inspect())["name"], "Async handle")
            duplicate = await cube.duplicate()
            self.assertEqual(duplicate.id, 2)
            await cube.rename("Async renamed through handle")
            self.assertEqual((await app.object(cube))["name"], "Async renamed through handle")

    async def test_transport_failure_does_not_retry_a_mutation_implicitly(self):
        app = AsyncClient(binary=BINARY)
        await app.connect()
        await app.close()
        with self.assertRaises(EzeeError) as raised:
            await app.command("scene.create_cube", name="closed", size=1.0)
        self.assertEqual(raised.exception.code, "service_closed")

    async def test_generated_native_action_surface_requires_a_bridge(self):
        async with AsyncClient(binary=BINARY) as app:
            with self.assertRaises(EzeeError) as raised:
                await app.actions.ui_frame_all()
            self.assertEqual(raised.exception.code, "bridge_required")


if __name__ == "__main__":
    unittest.main()
