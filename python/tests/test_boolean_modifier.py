"""Real live Boolean edits with an analytic tetrahedron volume oracle."""
from __future__ import annotations

import asyncio
import copy
import json
import os
from pathlib import Path
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator
from ezee import AsyncClient, AsyncObjectHandle, Client, EzeeError, ModifierHandle, ObjectHandle
from ezee.mcp import Server
from examples.boolean_modifier_demo import mesh_volume, run_example, write_boolean_fixture

ROOT=Path(__file__).resolve().parents[2]
BINARY=os.environ.get("EZEE_BINARY",str(ROOT/"target/debug/ezee.exe"))
SOURCE_VOLUME=8/6


def expected_volume(operation, offset=.25):
    overlap=max(0,2-3*offset)**3/6
    return {"intersection":overlap,"difference":SOURCE_VOLUME-overlap,"union":2*SOURCE_VOLUME-overlap}[operation]


def import_fixture(app, path, *, offsets=(0.0,.25)):
    write_boolean_fixture(path,offsets=offsets)
    return [app.object_handle(value) for value in app.import_gltf(path)["report"]["object_ids"]]


class BooleanModifierTests(unittest.TestCase):
    def assert_volume(self, mesh, expected):
        self.assertAlmostEqual(mesh_volume(mesh),expected,places=5)
        self.assertTrue(mesh["faces"])
        edges={}
        for face in mesh["faces"]:
            loop=face["vertices"]
            for a,b in zip(loop,loop[1:]+loop[:1]):
                edges.setdefault(tuple(sorted((a,b))),[]).append((a,b))
        for uses in edges.values():
            self.assertEqual(len(uses),2,"closed output must use every edge exactly twice")
            self.assertEqual(uses[0],uses[1][::-1],"shared edge orientations must oppose")

    def assert_atomic_error(self,app,action):
        before,log=app.inspect(),app.command_log()
        with self.assertRaises(EzeeError) as context:
            action()
        self.assertEqual(app.inspect(),before)
        self.assertEqual(app.command_log(),log)
        return str(context.exception)

    def test_three_real_operations_match_analytic_overlap_keep_sources_and_read_state(self):
        with tempfile.TemporaryDirectory() as folder:
            for suffix in [".gltf",".glb"]:
                for operation in ["union","intersection","difference"]:
                    with self.subTest(suffix=suffix,operation=operation),Client(BINARY) as app:
                        capability=app.compatibility()["boolean_modifier"]
                        self.assertTrue(capability["available"])
                        self.assertEqual(capability["add_command"],"modifier.add_boolean")
                        self.assertFalse(capability["formal_error_certificate"])
                        target,tool=import_fixture(app,Path(folder)/("independent"+suffix))
                        source=copy.deepcopy(target.inspect()["mesh"])
                        tool_source=copy.deepcopy(tool.inspect()["mesh"])
                        modifier=target.add_boolean(tool,operation=operation.upper())
                        self.assertIsInstance(modifier,ModifierHandle)
                        self.assertEqual(modifier.data()["type"],"boolean")
                        self.assertEqual(modifier.data()["data"]["operand_object_id"],int(tool))
                        before,log=app.inspect(),app.command_log()
                        mesh=target.evaluate()["mesh"]
                        self.assert_volume(mesh,expected_volume(operation))
                        self.assertEqual(target.evaluate("render")["mesh"],mesh)
                        self.assertEqual(target.inspect()["mesh"],source)
                        self.assertEqual(tool.inspect()["mesh"],tool_source)
                        self.assertEqual(app.inspect(),before)
                        self.assertEqual(app.command_log(),log)

    def test_live_operand_motion_and_sampled_frames_change_cut_and_dependency_key(self):
        with tempfile.TemporaryDirectory() as folder,Client(BINARY) as app:
            target,tool=import_fixture(app,Path(folder)/"animated.glb")
            target.add_boolean(tool)
            original=target.evaluate()
            base=copy.deepcopy(tool.inspect()["transform"])
            shifted=copy.deepcopy(base)
            shifted["translation"]=[.125,-.125,.125]
            tool.transform(shifted)
            moved=target.evaluate()
            self.assertNotEqual(moved["dependency_key"],original["dependency_key"])
            self.assert_volume(moved["mesh"],expected_volume("difference",.375))
            app.undo()
            self.assertEqual(target.evaluate()["mesh"],original["mesh"])
            app.redo()
            self.assertEqual(target.evaluate()["mesh"],moved["mesh"])
            app.set_transform_keyframe(tool,0,base)
            app.set_transform_keyframe(tool,24,shifted)
            before=app.inspect()
            for frame,offset in [(0,.25),(12,.3125),(24,.375)]:
                self.assert_volume(target.evaluate(frame=frame)["mesh"],expected_volume("difference",offset))
            self.assertEqual(app.inspect(),before)

    def test_transitive_operand_edits_invalidate_root_and_survive_reopen(self):
        with tempfile.TemporaryDirectory() as folder,Client(BINARY) as app:
            folder=Path(folder)
            a,b,c=import_fixture(app,folder/"transitive.glb",offsets=(0.,4.,8.))
            b.add_boolean(c,operation="union")
            a.add_boolean(b,operation="union")
            original=a.evaluate()
            self.assert_volume(original["mesh"],3*SOURCE_VOLUME)
            c.add_transform({"translation":[.25,.125,.375],"rotation_degrees":[0,0,0],"scale":[1,1,1]})
            edited=a.evaluate()
            self.assertNotEqual(original["dependency_key"],edited["dependency_key"])
            self.assertNotEqual(original["mesh"],edited["mesh"])
            self.assert_volume(edited["mesh"],3*SOURCE_VOLUME)
            project=folder/"live.ezee"
            app.save(project)
            with Client(BINARY,project=project) as opened:
                self.assertEqual(opened.evaluate(a)["mesh"],edited["mesh"])
                self.assertEqual(opened.evaluate(a)["dependency_key"],edited["dependency_key"])

    def test_undo_save_replay_without_source_then_apply_keeps_operand(self):
        with tempfile.TemporaryDirectory() as folder,Client(BINARY) as app:
            folder=Path(folder)
            source=folder/"remove-me.glb"
            target,tool=import_fixture(app,source)
            before=app.inspect()["digest"]
            modifier=app.add_boolean(target,tool)
            expected=target.evaluate()["mesh"]
            digest=app.inspect()["digest"]
            app.undo()
            self.assertEqual(app.inspect()["digest"],before)
            app.redo()
            self.assertEqual(app.inspect()["digest"],digest)
            project=folder/"saved.ezee"
            app.save(project)
            log=app.command_log()
            source.unlink()
            base=folder/"embedded-base.ezee"
            base.write_text(json.dumps(log["base"]),encoding="utf-8")
            for path,replay in [(project,False),(base,True)]:
                with Client(BINARY,project=path) as reopened:
                    if replay:
                        reopened.replay_command_log(log)
                    self.assertEqual(reopened.inspect()["digest"],digest)
                    self.assertEqual(reopened.evaluate(target)["mesh"],expected)
            tool_before=tool.inspect()
            modifier.apply()
            self.assertEqual(target.inspect()["mesh"],expected)
            self.assertEqual(target.inspect()["modifiers"],[])
            self.assertEqual(tool.inspect(),tool_before)
            self.assertEqual(target.evaluate()["mesh"],expected)

    def test_target_cut_material_mapping_flags_and_uvs_are_editable(self):
        with tempfile.TemporaryDirectory() as folder,Client(BINARY) as app:
            target,tool=import_fixture(app,Path(folder)/"materials.glb")
            app.add_material_slot(target,tool.inspect()["material_slots"][0])
            modifier=target.add_boolean(tool,operand_material_slot=1)
            mapped=target.evaluate()["mesh"]
            self.assertTrue(any(face.get("material_slot")==0 for face in mapped["faces"]))
            self.assertTrue(any(face.get("material_slot")==1 for face in mapped["faces"]))
            self.assertEqual(len(mapped["uv0"]),len(mapped["faces"]))
            self.assertFalse(mapped.get("corner_normals",{}))
            entry=modifier.data()
            entry["data"]["operand_material_slot"]=None
            modifier.set(entry)
            fallback=target.evaluate()["mesh"]
            self.assertTrue(any(face.get("material_slot") is None for face in fallback["faces"]))
            self.assertFalse(any(face.get("material_slot")==1 for face in fallback["faces"]))
            entry["data"]["show_viewport"]=False
            modifier.set(entry)
            self.assert_volume(target.evaluate()["mesh"],SOURCE_VOLUME)
            self.assert_volume(target.evaluate("render")["mesh"],expected_volume("difference"))
            entry["data"]["enabled"]=False
            modifier.set(entry)
            self.assert_volume(target.evaluate("render")["mesh"],SOURCE_VOLUME)
            entry["data"].update(operand_material_slot=99,enabled=False)
            self.assertIn("material slot",self.assert_atomic_error(app,lambda:modifier.set(entry)))

    def test_cycles_missing_self_delete_and_invalid_operation_are_atomic(self):
        with tempfile.TemporaryDirectory() as folder,Client(BINARY) as app:
            a,b,c=import_fixture(app,Path(folder)/"references.glb",offsets=(0.,4.,8.))
            a.add_boolean(b,operation="union")
            b.add_boolean(c,operation="union")
            self.assertIn("cycle",self.assert_atomic_error(app,lambda:c.add_boolean(a,operation="union")))
            self.assertIn("missing operand",self.assert_atomic_error(app,c.delete))
            self.assert_atomic_error(app,lambda:a.add_boolean(a))
            self.assert_atomic_error(app,lambda:a.add_boolean(999999))
            before,log=app.inspect(),app.command_log()
            with self.assertRaises(ValueError):
                a.add_boolean(b,operation="xor")
            self.assertEqual(app.inspect(),before)
            self.assertEqual(app.command_log(),log)

    def test_generated_sync_async_handles_and_mcp_use_the_same_runtime_schema(self):
        with tempfile.TemporaryDirectory() as folder:
            source=Path(folder)/"transports.glb"
            write_boolean_fixture(source)
            with Client(BINARY) as app:
                target,tool=app.import_gltf(source)["report"]["object_ids"]
                args={"object_id":target,"operand_object_id":tool,"name":"Schema CSG",
                    "operation":"difference","operand_material_slot":None}
                catalog=app.command_registry("modifier.add_boolean",include_schemas=True)["commands"][0]
                Draft7Validator(catalog["input_schema"]).validate(args)
                command={"command":"modifier.add_boolean","args":args}
                before=app.inspect()
                preview=app.batch([command],dry_run=True)
                self.assertEqual(app.inspect(),before)
                result=app.commands.modifier_add_boolean(**args)
                self.assertEqual(result,preview["results"][0]["data"])
                Draft7Validator(catalog["output_schema"]).validate(preview["results"][0])
                expected=app.evaluate(target)["mesh"]
                app.undo()
                server=Server(app)
                execute=next(tool for tool in server.tools if tool["name"]=="ezee_execute")
                state=app.inspect()
                arguments={"project_id":state["project_id"],"expected_revision":state["revision"],"commands":[command]}
                Draft7Validator(execute["inputSchema"]).validate(arguments)
                response=server.handle({"jsonrpc":"2.0","id":1,"method":"tools/call",
                    "params":{"name":"ezee_execute","arguments":arguments}})["result"]
                self.assertFalse(response["isError"],response)
                Draft7Validator(execute["outputSchema"]).validate(response["structuredContent"])
                self.assertEqual(app.evaluate(target)["mesh"],expected)

            async def run():
                async with AsyncClient(BINARY) as app:
                    target,tool=(await app.import_gltf(source))["report"]["object_ids"]
                    modifier=await app.add_boolean(target,tool,operation="union")
                    self.assertIsInstance(modifier,int)
                    self.assert_volume((await app.evaluate(target))["mesh"],expected_volume("union"))
                    await app.modifier_remove(target,modifier)
                    handle=app.object_handle(target)
                    modifier=await handle.add_boolean(app.object_handle(tool))
                    self.assertGreater(modifier,0)
                    self.assert_volume((await handle.evaluate())["mesh"],expected_volume("difference"))
            asyncio.run(run())
        for cls in [Client,ObjectHandle,AsyncClient,AsyncObjectHandle]:
            typing.get_type_hints(cls.add_boolean)

    def test_example_creates_live_project_preview_and_replayable_journal(self):
        with tempfile.TemporaryDirectory() as folder:
            report=run_example(BINARY,Path(folder)/"boolean.ezee",width=64,height=48,samples=1)
            self.assertTrue(report["scene_and_history_unchanged"] and report["journal_replay"])
            self.assertAlmostEqual(report["volume"],expected_volume("difference"),places=5)
            for name in ["project","source","base","command_log","preview"]:
                self.assertTrue(Path(report[name]).is_file())
            self.assertTrue(Path(report["preview"]).read_bytes().startswith(b"\x89PNG\r\n\x1a\n"))
            with Client(BINARY,project=report["project"]) as app:
                self.assertEqual(app.object(report["object_ids"][0])["modifiers"][0]["type"],"boolean")
                self.assertTrue(app.object(report["object_ids"][1])["hidden"])


if __name__=="__main__":
    unittest.main()
