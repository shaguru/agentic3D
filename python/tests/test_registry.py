"""Contract tests use the real Rust service and standard JSON Schema validation."""
import inspect
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import typing
import unittest

from jsonschema import Draft7Validator

from ezee import Client, EzeeError
from ezee.actions import ACTION_NAMES, Actions
from ezee.commands import Commands


ROOT = Path(__file__).resolve().parents[2]
BINARY = os.environ.get("EZEE_BINARY", str(ROOT / "target/debug" /
                       ("ezee.exe" if os.name == "nt" else "ezee")))


class RecordingClient(Client):
    def batch(self, commands, *, dry_run=False):
        self.last_commands = commands
        result = super().batch(commands, dry_run=dry_run)
        self.last_execution = result
        return result


class RegistryTests(unittest.TestCase):
    def test_combined_public_registry_matches_cli_and_protocol(self):
        cli = subprocess.run([BINARY, "registry", "--json"], check=True,
                             capture_output=True, text=True, encoding="utf-8")
        cli_document = json.loads(cli.stdout)
        with Client(BINARY) as app:
            document = app.registry(include_schemas=True)
            self.assertEqual(document, cli_document)
            self.assertEqual(document["version"], 1)
            self.assertEqual(document["counts"], {"commands": 121, "actions": 59, "entries": 180})
            self.assertEqual({entry["kind"] for entry in document["entries"]},
                             {"scene_command", "native_action"})
            self.assertEqual(app.compatibility()["public_registry"]["version"], 1)
            description = app.request("protocol.describe")
            self.assertIn("registry.discover", description["methods"])
            with self.assertRaises(EzeeError):
                app.registry("unknown.registry.entry")

    def test_discovery_cli_rpc_schemas_docs_and_codegen_stay_in_sync(self):
        cli = subprocess.run([BINARY, "commands", "--json"], check=True,
                             capture_output=True, text=True, encoding="utf-8")
        with Client(BINARY) as app:
            before = app.inspect()
            full = app.command_registry(include_schemas=True)
            self.assertEqual(full, json.loads(cli.stdout))
            compact = app.command_registry()
            self.assertLess(len(json.dumps(compact)), len(json.dumps(full)) // 2)
            self.assertEqual(len(full["commands"]), 121)
            for entry in full["commands"]:
                with self.subTest(command=entry["name"]):
                    self.assertTrue((ROOT / entry["docs"].split("#")[0]).is_file())
                    self.assertEqual(entry["permissions"], ["document.write"])
                    self.assertTrue(entry["requires_revision"])
                    for key in ("input_schema", "output_schema", "command_schema"):
                        Draft7Validator.check_schema(entry[key])
                    method = getattr(Commands, entry["python_method"])
                    signature = inspect.signature(method)
                    fields = entry["input_schema"].get("properties", {})
                    self.assertEqual(set(signature.parameters) - {"self"}, set(fields))
                    typing.get_type_hints(method)
                    for argument in entry["input_schema"].get("required", []):
                        self.assertIs(signature.parameters[argument].default, inspect.Parameter.empty)
                    self.assertEqual(app.command_registry(entry["name"])["commands"], [entry])
            with self.assertRaises(EzeeError):
                app.command_registry("mesh.unknown")
            with self.assertRaises(EzeeError):
                app.request("command.registry", {"unknown": True})
            self.assertEqual(before, app.inspect())
        result = subprocess.run([sys.executable, str(ROOT / "tools/generate_commands.py"),
                                 "--binary", BINARY, "--check"], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_generated_native_action_methods_match_public_registry(self):
        with Client(BINARY) as app:
            names = {entry["name"] for entry in app.registry()["entries"]
                     if entry["kind"] == "native_action"}
        self.assertEqual(set(ACTION_NAMES), names)
        for name in names:
            self.assertTrue(hasattr(Actions, name.replace(".", "_")), name)

    def test_all_generated_commands_match_real_request_and_result_contracts(self):
        with tempfile.TemporaryDirectory() as folder, RecordingClient(BINARY) as app:
            entries = {entry["name"]: entry for entry in
                       app.command_registry(include_schemas=True)["commands"]}
            exercised = set()

            def run(command_name, **args):
                entry = entries[command_name]
                Draft7Validator(entry["input_schema"]).validate(args)
                data = getattr(app.commands, entry["python_method"])(**args)
                result = app.last_execution["results"][0]
                self.assertEqual(result["result"], entry["result"], command_name)
                Draft7Validator(entry["output_schema"]).validate(result)
                Draft7Validator(entry["command_schema"]).validate(app.last_commands[0])
                self.assertEqual(data, result["data"])
                exercised.add(command_name)
                return data

            def cube():
                return app.create_cube("Registry fixture")

            obj = run("scene.create_cube", name="Typed fixture", size=2.0)["id"]
            run("scene.create_plane", name="Typed plane", width=2.0, length=3.0,
                segments_x=2, segments_y=3)
            run("scene.create_cylinder", name="Typed cylinder", radius=1.0,
                depth=2.0, segments=8, height_segments=2, capped=True)
            run("scene.create_uv_sphere", name="Typed sphere", radius=1.0,
                segments=8, rings=4)
            run("scene.select_object", id=obj)
            # Exercise the multi-object selection command through the generated
            # Python surface so the exhaustive registry contract covers its
            # replace/add/subtract wire shape as well as the legacy single
            # object helper.
            selection_peer = cube()
            run("scene.select_objects", object_ids=[obj, selection_peer],
                operation="replace", active_object=selection_peer)
            run("scene.clear_selection")
            self.assertNotIn("args", app.last_commands[0])
            run("mesh.select_vertices", object_id=obj, vertex_ids=[1])
            run("selection.modify_components", object_id=obj, mode="vertex", operation="grow", seeds={"vertices": [1]})
            run("selection.save_set", name="typed-vertices")
            run("selection.apply_set", name="typed-vertices")
            run("selection.delete_set", name="typed-vertices")
            run("selection.shortest_path", object_id=obj,
                endpoints={"mode": "vertices", "start": 1, "end": 7})
            self.assertEqual(app.inspect()["selection"], {
                "active_object": obj, "vertices": [1, 2, 3, 7],
                "edges": [], "faces": [],
            })
            run("mesh.select_edges", object_id=obj, edges=[{"from": 1, "to": 2}])
            run("mesh.select_faces", object_id=obj, face_ids=[10])
            transform = {"translation": [1.0, 0.0, 0.0], "rotation_degrees": [0.0]*3, "scale": [1.0]*3}
            run("scene.transform", object_id=obj, transform=transform)
            run("scene.transform_objects", updates=[
                {"object_id": obj, "transform": transform},
                {"object_id": selection_peer, "transform": {
                    "translation": [2.0, 0.0, 0.0],
                    "rotation_degrees": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.0, 1.0],
                }},
            ])
            run("scene.set_origin", object_id=obj, pivot=[0.1, 0.2, -0.3])
            run("scene.freeze_transforms", object_id=obj)
            run("scene.reset_transforms", object_id=cube())
            run("scene.freeze_transform_channels", object_id=obj,
                channels={"translation": False, "rotation": True, "scale": False})
            run("scene.reset_transform_channels", object_id=cube(),
                channels={"translation": False, "rotation": False, "scale": True})
            run("mesh.transform_components", object_id=obj, targets={"faces": [10]}, transform={"translation": [0.0, 0.0, 0.1], "rotation_degrees": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0]})
            run("scene.rename", object_id=obj, name="Typed renamed")
            run("scene.hide", object_id=obj, hidden=True)
            run("scene.hide", object_id=obj, hidden=False)
            duplicate = run("scene.duplicate", object_id=obj)["id"]
            run("scene.delete", object_id=duplicate)

            detached = run("mesh.detach_faces", object_id=cube(), face_ids=[10],
                           name="Typed detached cap", copy=True)["object_id"]
            run("scene.attach_objects", target_object_id=cube(), object_ids=[detached],
                bake_evaluated=False, evaluation_target="viewport")

            cap = run("mesh.inset", object_id=obj, face_ids=[10], amount=0.2)["change"]["selected_faces"]
            run("mesh.extrude", object_id=obj, face_ids=cap, distance=0.4)
            run("mesh.inset_options", object_id=cube(), face_ids=[10], amount=0.2,
                percentage=True, individual=False)
            run("mesh.extrude_options", object_id=cube(), face_ids=[10, 14], distance=0.4,
                individual=True, direction=None)
            run("mesh.extrude_to_target", object_id=cube(), face_id=10,
                target=[0.0, 0.0, 2.0])
            normals_plane = app.create_plane("Typed normals", width=2.0, length=2.0)
            normals_faces = [face["id"] for face in app.object(normals_plane)["mesh"]["faces"]]
            run("mesh.flip_normals", object_id=int(normals_plane), face_ids=normals_faces)
            run("mesh.recalculate_normals", object_id=int(normals_plane))
            run("mesh.align_normals", object_id=int(normals_plane), face_ids=normals_faces,
                reference_face_id=normals_faces[0])
            run("mesh.loop_cut", object_id=cube(), edge={"from": 1, "to": 2}, position=0.4)
            slide_obj = cube()
            loops = run("mesh.loop_cut_multiple", object_id=slide_obj,
                        edge={"from": 1, "to": 2}, count=3, slide=0.2)["change"]["selected_edges"]
            run("mesh.slide_edges", object_id=slide_obj, edges=loops, factor=0.2)
            run("mesh.loop_cut_offset", object_id=cube(), edge={"from": 1, "to": 2},
                count=3, offset=0.15)
            knife_plane = app.create_plane("Typed knife", width=2.0, length=2.0)
            knife_face = app.object(knife_plane)["mesh"]["faces"][0]
            corners = knife_face["vertices"]
            knife = run("mesh.knife", object_id=int(knife_plane), cuts=[{
                "face_id": knife_face["id"],
                "start": {"kind": "edge", "edge": {"from": corners[0], "to": corners[1]},
                          "position": 0.25},
                "end": {"kind": "edge", "edge": {"from": corners[2], "to": corners[3]},
                        "position": 0.75},
            }])
            self.assertEqual(len(knife["change"]["selected_edges"]), 1)
            run("mesh.bevel", object_id=cube(), width=0.1, segments=2, profile=0.5)
            run("mesh.bevel_edges", object_id=cube(), edges=[{"from": 1, "to": 2}], width=0.1, segments=2, profile=0.5)
            run("mesh.bevel_options", object_id=cube(), width=0.1, segments=2,
                profile=0.5, miter="patch", clamp_overlap=True)
            run("mesh.bevel_edges_options", object_id=cube(), edges=[{"from": 1, "to": 2}],
                width=0.1, segments=2, profile=0.5, miter="sharp", clamp_overlap=False)
            run("mesh.bevel_vertices", object_id=cube(), vertex_ids=[1], width=0.1, segments=1, profile=0.5)
            rim_sheet = app.create_plane("Typed rim")
            run("mesh.roll_boundary_edge", object_id=int(rim_sheet), edge={"from": 1, "to": 2},
                radius=0.25, segments=4, side="along_normal")
            boundary_panel = app.create_plane("Typed boundary bevel", width=2.0, length=2.0)
            run("mesh.bevel_boundary_vertices", object_id=int(boundary_panel),
                vertex_ids=[1, 2], width=0.1, segments=2, profile=0.5,
                clamp_overlap=False)
            open_book = cube()
            app.delete_faces(open_book, [10, 12, 13, 14])
            interior_edges = [entry["edge"] for entry in app.edges(open_book)
                              if len(entry["faces"]) == 2]
            run("mesh.bevel_edges_open", object_id=open_book, edges=interior_edges,
                width=0.1, segments=2, profile=0.5, miter="auto", clamp_overlap=False)
            run("mesh.merge_vertices", object_id=cube(), vertex_ids=[1, 2], distance=2.01)
            dissolve_grid = app.create_plane("Typed dissolve", width=4.0, length=2.0,
                                             segments_x=2, segments_y=1)
            run("mesh.dissolve_edges", object_id=int(dissolve_grid),
                edges=[{"from": 2, "to": 5}])
            run("mesh.dissolve_vertices", object_id=int(dissolve_grid), vertex_ids=[2, 5])
            bridge = cube()
            app.delete_faces(bridge, [11, 12, 13, 14])
            run("mesh.bridge_edge_loops", object_id=bridge,
                edges=[entry["edge"] for entry in app.edges(bridge) if len(entry["faces"]) == 1],
                spans=3, twist=1, taper=1.2)
            connect = cube()
            app.delete_faces(connect, [11, 12, 13, 14])
            connect_mesh = app.object(connect)["mesh"]
            positions = {vertex["id"]: vertex["position"]
                         for vertex in connect_mesh["vertices"]}
            connect_edges = [entry["edge"] for entry in app.edges(connect)
                             if len(entry["faces"]) == 1]
            lower = next(edge for edge in connect_edges if positions[edge["from"]][2] < 0.0)
            upper = next(edge for edge in connect_edges if positions[edge["from"]][2] > 0.0)
            connected = run("mesh.connect_boundary_edges", object_id=connect, edges=[lower, upper])
            self.assertEqual(connected["change"]["created_faces"], [15])
            self.assertEqual(connected["change"]["selected_faces"], [15])
            self.assertEqual(len(app.object(connect)["mesh"]["faces"]), 3)
            interior_connect = cube()
            connected = run("mesh.connect_edges", object_id=interior_connect,
                            edges=[{"from": vertex, "to": vertex + 4} for vertex in range(1, 5)],
                            segments=2, slide=0.25)
            self.assertEqual(len(connected["change"]["selected_edges"]), 8)
            self.assertEqual(len(app.object(interior_connect)["mesh"]["faces"]), 14)
            run("mesh.delete_faces", object_id=cube(), face_ids=[10])
            repaired = cube()
            app.delete_faces(repaired, [10])
            cap = run("mesh.fill_holes", object_id=repaired,
                      edges=[e["edge"] for e in app.edges(repaired) if len(e["faces"]) == 1])["change"]["created_faces"]
            triangles = run("mesh.triangulate_faces", object_id=repaired, face_ids=cap)
            run("mesh.quadrangulate_faces", object_id=repaired,
                face_ids=triangles["change"]["selected_faces"])
            run("mesh.delete_edges", object_id=cube(), edges=[{"from": 1, "to": 2}])
            run("mesh.delete_vertices", object_id=cube(), vertex_ids=[1])
            uv_obj = cube()
            run("mesh.uv_box_project", object_id=uv_obj, tiles_per_meter=1.0)
            run("mesh.uv_set", object_id=uv_obj, faces=[{"face_id": 10, "corners": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]}])
            run("mesh.uv_transform", object_id=uv_obj, face_ids=[10], translation=[.25, -.5],
                rotation_degrees=45.0, scale=[.5, 1.5], pivot=[.5, .5])
            run("mesh.uv_pack_grid", object_id=uv_obj, face_ids=[10], padding=0.1)
            run("mesh.uv_pack_islands", object_id=uv_obj, padding=0.08)
            run("mesh.uv_unwrap_conformal", object_id=uv_obj)
            named_uv_faces = [
                {"face_id": face["id"],
                 "corners": [[0.0, 0.0] for _ in face["vertices"]]}
                for face in app.object(uv_obj)["mesh"]["faces"]
            ]
            run("mesh.named_uv_set", object_id=uv_obj, name="lightmap",
                faces=named_uv_faces)
            run("mesh.named_uv_transform", object_id=uv_obj, name="lightmap",
                face_ids=[10], translation=[0.1, -0.2], rotation_degrees=15.0,
                scale=[1.1, 0.9], pivot=[0.5, 0.5])
            run("mesh.named_uv_clear", object_id=uv_obj, name="lightmap")
            run("mesh.uv_clear", object_id=uv_obj)

            mod_obj = cube()
            modifier = run("modifier.add_bevel", object_id=mod_obj, name="Bevel", width=0.1, segments=2, profile=0.5)["modifier_id"]
            self.assertNotIn("edge_mask", app.last_commands[0]["args"])
            setting = app.object(mod_obj)["modifiers"][0]
            setting["data"]["width"] = 0.15
            run("modifier.set", object_id=mod_obj, modifier=setting)
            run("modifier.move", object_id=mod_obj, modifier_id=modifier, index=0)
            run("modifier.remove", object_id=mod_obj, modifier_id=modifier)
            option_modifier = run("modifier.add_bevel_options", object_id=mod_obj,
                                  name="Options", width=0.1, segments=2, profile=0.5,
                                  miter="sharp", clamp_overlap=True)["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=option_modifier)
            modifier = app.add_bevel(mod_obj, 0.1)
            run("modifier.apply", object_id=mod_obj, modifier_id=modifier, target="viewport")
            mirror = run("modifier.add_mirror", object_id=mod_obj, name="Mirror", axis="x")["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=mirror)
            simple = run("modifier.add_simple_deform", object_id=mod_obj, name="Simple",
                         mode="twist", axis="z", angle_degrees=20.0, factor=0.0,
                         length=2.0, origin=[0.0, 0.0, 0.0])["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=simple)
            array = run("modifier.add_array", object_id=mod_obj, name="Array", count=2,
                        offset=[2.0, 0.0, 0.0], object_offset=transform)["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=array)
            solidify = run("modifier.add_solidify", object_id=mod_obj, name="Solidify",
                           thickness=0.1, offset=0.0)["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=solidify)
            subdivision = run("modifier.add_subdivision", object_id=mod_obj, name="Subdivision",
                               levels=1, render_levels=1)["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=subdivision)
            weighted = run("modifier.add_weighted_normal", object_id=mod_obj,
                           name="Weighted Normal", strength=1.0)["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=weighted)
            xform = run("modifier.add_transform", object_id=mod_obj, name="XForm",
                        transform=transform)["modifier_id"]
            run("modifier.remove", object_id=mod_obj, modifier_id=xform)

            boolean_target, boolean_operand = cube(), cube()
            boolean_id = run("modifier.add_boolean", object_id=boolean_target,
                             name="Live Boolean", operand_object_id=boolean_operand,
                             operation="union", operand_material_slot=None)["modifier_id"]
            run("modifier.remove", object_id=boolean_target, modifier_id=boolean_id)

            material = {"name": "Typed paint", "base_color": [0.2, 0.3, 0.4, 1.0], "metallic": 0.2, "roughness": 0.5}
            run("material.create", material=material)
            material["roughness"] = 0.6
            run("material.set", name=material["name"], material=material)
            run("material.assign", object_id=obj, material=material["name"])
            run("material.unassign", object_id=obj)
            run("material.remove", name=material["name"])
            slot_material = {"name": "Slot paint", "base_color": [0.8, 0.2, 0.1, 1.0], "metallic": 0.0, "roughness": 0.4}
            run("material.create", material=slot_material)
            run("material.add_slot", object_id=obj, material=slot_material["name"])
            run("material.assign_faces", object_id=obj, face_ids=[9], slot=0)
            run("material.clear_faces", object_id=obj, face_ids=[9])
            run("material.remove_slot", object_id=obj, slot=0)
            run("material.remove", name=slot_material["name"])
            self.assertNotIn("unassign", app.last_commands[0]["args"])
            run("render.settings", settings={"width": 32, "height": 24, "samples": 1})
            run("render.apply_light_preset", preset="studio")
            run("animation.set_settings", settings={"frame_start": 0.0, "frame_end": 20.0, "frame_rate": 24.0})
            run("animation.set_frame", frame=10.0)
            anim_obj = cube()
            action_keyframes = [
                {"frame": 0.0, "transform": {"translation": [0.0, 0.0, 0.0],
                                                 "rotation_degrees": [0.0, 0.0, 0.0],
                                                 "scale": [1.0, 1.0, 1.0]}},
                {"frame": 10.0, "transform": transform},
            ]
            run("animation.add_action", action={"name": "Registry Action",
                                                  "transform_tracks": [{"object_id": anim_obj,
                                                                        "keyframes": action_keyframes}],
                                                  "shape_key_tracks": []})
            run("animation.duplicate_action", source="Registry Action",
                name="Registry Action Copy")
            run("animation.assign_action", object_id=anim_obj,
                action="Registry Action Copy")
            run("animation.add_clip", clip={"name": "Registry Clip",
                                              "action": "Registry Action Copy",
                                              "frame_start": 0.0, "frame_end": 20.0,
                                              "action_frame_start": 0.0,
                                              "action_frame_end": 10.0,
                                              "looped": False})
            run("animation.insert_transform_keyframe", object_id=anim_obj, frame=0.0)
            run("animation.set_transform_keyframe", object_id=anim_obj, keyframe={"frame": 10.0, "transform": transform})
            run("animation.remove_transform_keyframe", object_id=anim_obj, frame=0.0)
            property_modifier = run("modifier.add_transform", object_id=anim_obj,
                                    name="Property XForm", transform=transform)["modifier_id"]
            property_target = {"type": "modifier", "object_id": anim_obj,
                               "modifier_id": property_modifier, "property": "transform_translation_x"}
            run("animation.set_property_keyframe", target=property_target,
                keyframe={"frame": 0.0, "value": 1.0})
            run("animation.insert_property_keyframe", target=property_target, frame=10.0)
            run("animation.remove_property_keyframe", target=property_target, frame=10.0)
            run("animation.clear_property_track", target=property_target)
            key = run("animation.add_shape_key", object_id=anim_obj, name="Stretch")["shape_key_id"]
            shape = app.object(anim_obj)["shape_keys"][0]
            shape["name"] = "Stretch renamed"
            run("animation.set_shape_key", object_id=anim_obj, shape_key=shape)
            run("animation.set_shape_key_vertices", object_id=anim_obj, shape_key_id=key, vertices=[{"vertex_id": 1, "position": [-1.0, -1.0, -1.5]}])
            run("animation.transform_shape_key", object_id=anim_obj, shape_key_id=key,
                targets={"vertices": [7]}, transform={"translation": [0.0, 0.0, 0.25], "rotation_degrees": [0.0]*3, "scale": [1.0]*3})
            run("animation.set_shape_key_keyframe", object_id=anim_obj, shape_key_id=key, frame=10.0, weight=0.8)
            run("animation.remove_shape_key_keyframe", object_id=anim_obj, shape_key_id=key, frame=10.0)
            run("animation.remove_shape_key", object_id=anim_obj, shape_key_id=key)

            imported_mesh = app.object(cube())["mesh"]
            run("scene.import_data", data={
                "objects": [{"name": "Imported", "mesh": imported_mesh, "transform": transform,
                             "material": None, "transform_keyframes": []}],
                "materials": [], "render_camera": None, "lights": [],
                "frame_rate": None, "current_frame": None,
            })
            union_target = cube()
            union_operand = cube()
            app.transform_components(
                union_operand,
                targets={"vertices": list(range(1, 9))},
                transform={"translation": [3.0, 0.0, 0.0],
                           "rotation_degrees": [0.0, 0.0, 0.0],
                           "scale": [1.0, 1.0, 1.0]},
            )
            run("mesh.boolean_union_disjoint", target_object_id=union_target,
                operand_object_id=union_operand)
            box_target = cube()
            box_operand = cube()
            app.transform_components(
                box_operand,
                targets={"vertices": list(range(1, 9))},
                transform={"translation": [1.0, 0.0, 0.0],
                           "rotation_degrees": [0.0, 0.0, 0.0],
                           "scale": [1.0, 1.0, 1.0]},
            )
            run("mesh.boolean_boxes", target_object_id=box_target,
                operand_object_id=box_operand, operation="intersection")
            destructive_mirror = cube()
            run("mesh.mirror", object_id=destructive_mirror, axis="x",
                merge=True, clipping=True, bisect=True, merge_distance=0.001)
            self.assertEqual(exercised, set(entries))
            digest = app.inspect()["digest"]
            path = Path(folder) / "registry.ezee"
            app.save(path)
            with Client(BINARY, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
            journal = app.command_log()
            base_path = Path(folder) / "registry-base.ezee"
            base_path.write_text(json.dumps(journal["base"]), encoding="utf-8")
            with Client(BINARY, project=base_path) as replayed:
                replayed.replay_command_log(journal)
                self.assertEqual(replayed.inspect(), app.inspect())


if __name__ == "__main__":
    unittest.main()


