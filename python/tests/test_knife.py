"""Knife paths exercise the real shared command through sync/generated/async SDKs."""
from __future__ import annotations
import asyncio
import copy
import json
import os
from pathlib import Path
import tempfile
import unittest
from jsonschema import Draft7Validator
from ezee import AsyncClient, Client, EzeeError

ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug/ezee.exe"))


def cut_for(mesh):
    face = mesh["faces"][0]
    vertices = face["vertices"]
    return {"face_id": face["id"],
            "start": {"kind": "edge", "edge": {"from": vertices[0], "to": vertices[1]}, "position": 0.25},
            "end": {"kind": "edge", "edge": {"from": vertices[2], "to": vertices[3]}, "position": 0.75}}


class KnifeTests(unittest.TestCase):
    def test_dry_run_history_invalid_rollback_save_replay_and_generated_schema(self):
        with tempfile.TemporaryDirectory() as folder, Client(BINARY) as app:
            plane = app.create_plane("Knife", width=4, length=4)
            mesh = plane.inspect()["mesh"]
            cuts = [cut_for(mesh)]
            command = {"command": "mesh.knife", "args": {"object_id": int(plane), "cuts": cuts}}
            source = app.inspect()["digest"]
            dry = app.batch([command], dry_run=True)
            self.assertEqual(app.inspect()["digest"], source)
            result = plane.knife(cuts)
            self.assertEqual(result, dry["results"][0]["data"])
            self.assertEqual(len(result["change"]["selected_edges"]), 1)
            after = app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"], source)
            state, journal = app.inspect(), app.command_log()
            for bad in [[], cuts + cuts, [dict(cuts[0], face_id=999999)]]:
                with self.assertRaises(EzeeError):
                    plane.knife(bad)
                self.assertEqual(app.inspect(), state)
                self.assertEqual(app.command_log(), journal)
            generated = app.commands.mesh_knife(object_id=int(plane), cuts=cuts)
            self.assertEqual(len(generated["change"]["selected_edges"]), 1)
            registry = app.command_registry("mesh.knife", include_schemas=True)["commands"][0]
            Draft7Validator(registry["input_schema"]).validate(command["args"])
            Draft7Validator(registry["output_schema"]).validate(
                {"result": "TopologyChanged", "data": generated})
            # Undo branches retain allocator watermarks, so validate this branch's exact digest.
            current = app.inspect()["digest"]
            path = Path(folder) / "knife.ezee"
            app.save(path)
            log = app.command_log()
            base = Path(folder) / "base.ezee"
            base.write_text(json.dumps(log["base"]), encoding="utf-8")
            with Client(BINARY, project=base) as replay:
                replay.replay_command_log(log)
                self.assertEqual(replay.inspect()["digest"], current)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], current)
                self.assertEqual(reopened.inspect()["schema_version"], 22)

    def test_async_client_and_handle_follow_shared_source_contract(self):
        async def run():
            async with AsyncClient(BINARY) as app:
                plane = await app.create_plane("Async knife", width=4, length=4)
                mesh = (await plane.inspect())["mesh"]
                result = await plane.knife([cut_for(mesh)])
                self.assertEqual(len(result["change"]["created_vertices"]), 2)
                self.assertEqual(len((await plane.inspect())["mesh"]["faces"]), 2)
        asyncio.run(run())
