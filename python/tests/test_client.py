import os
from pathlib import Path
import tempfile
import unittest
from ezee import Client, EzeeError


class IntegrationTests(unittest.TestCase):
    def test_generated_command_registry_and_typed_surface(self):
        with Client(self.binary) as app:
            compatibility = app.compatibility()
            self.assertEqual(compatibility["command_registry"]["version"], 1)
            self.assertFalse(compatibility["command_log"]["cross_version_replay"])
            compact = app.command_registry()
            self.assertEqual(compact["version"], 1)
            self.assertEqual(len(compact["commands"]), 121)
            self.assertNotIn("input_schema", compact["commands"][0])
            full = app.command_registry("scene.create_cube")
            self.assertEqual(len(full["commands"]), 1)
            self.assertEqual(full["commands"][0]["version"], 1)
            self.assertIn("input_schema", full["commands"][0])
            self.assertIn("output_schema", full["commands"][0])
            cube = app.commands.scene_create_cube(name="Generated", size=2.0)["id"]
            renamed = app.commands.scene_rename(object_id=cube, name="Generated renamed")
            self.assertEqual(renamed["ids"], [cube])
            self.assertEqual(app.object(cube)["name"], "Generated renamed")

    def test_native_action_registry_matches_shared_editor_metadata(self):
        with Client(self.binary) as app:
            registry = app.action_registry()
            self.assertEqual(registry["version"], 1)
            self.assertEqual(len(registry["actions"]), 59)
            loop_cut = app.action_registry("ui.loop_cut")["actions"][0]
            self.assertEqual(loop_cut["label"], "Insert loop through selected edge")
            self.assertEqual(loop_cut["execution_method"], "native.action")
            self.assertIn("input_schema", loop_cut)

    def test_public_registry_combines_commands_and_native_actions(self):
        with Client(self.binary) as app:
            registry = app.registry(include_schemas=True)
            self.assertEqual(registry["version"], 1)
            self.assertEqual(registry["counts"], {"commands": 121, "actions": 59, "entries": 180})
            entries = {entry["name"]: entry for entry in registry["entries"]}
            self.assertEqual(entries["mesh.extrude"]["kind"], "scene_command")
            self.assertIn("input_schema", entries["mesh.extrude"])
            self.assertEqual(entries["ui.loop_cut"]["kind"], "native_action")
            self.assertEqual(entries["ui.loop_cut"]["execution_method"], "native.action")
            self.assertEqual(app.registry("ui.loop_cut")["counts"]["entries"], 1)

    def test_native_action_requires_a_live_editor_bridge(self):
        with Client(self.binary) as app:
            with self.assertRaises(EzeeError) as error:
                app.native_action("ui.frame_all")
            self.assertEqual(error.exception.code, "bridge_required")
            with self.assertRaises(EzeeError) as generated_error:
                app.actions.ui_frame_all()
            self.assertEqual(generated_error.exception.code, "bridge_required")

    def test_named_selection_sets_round_trip_and_topology_invalidation(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "selection-sets.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Selection sets")
                app.command("mesh.select_faces", object_id=cube, face_ids=[10])
                app.save_selection_set("front-cap")
                self.assertEqual(app.selection_sets()["sets"]["front-cap"]["faces"], [10])
                app.command("scene.clear_selection")
                app.apply_selection_set("front-cap")
                self.assertEqual(app.inspect()["selection"]["faces"], [10])
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.selection_sets()["sets"]["front-cap"]["faces"], [10])
                reopened.delete_faces(cube, [10])
                self.assertNotIn("front-cap", reopened.selection_sets()["sets"])

    def test_rounded_edges_modifiers_profiles_and_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "rounded.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Rounded modifier")
                app.uv_box_project(cube)
                modifier_id = app.add_bevel(cube, .2, segments=6, profile=.5)
                evaluated = app.evaluate(cube)
                self.assertGreater(evaluated["stats"]["vertices"], 24)
                self.assertEqual(evaluated["stats"]["boundary_edges"], 0)
                self.assertEqual(len(app.object(cube)["mesh"]["vertices"]), 8)
                local = app.create_cube("Rounded edge")
                changed = app.bevel_edges(local, [{"from": 1, "to": 2}], .2,
                                          segments=6, profile=.7)
                self.assertEqual(len(changed["change"]["selected_faces"]), 6)
                before = app.inspect()
                with self.assertRaises(EzeeError):
                    app.bevel_edges(local, [app.edges(local)[0]["edge"]], .2, segments=17)
                self.assertEqual(app.inspect(), before)
                app.save(path)
                digest = app.inspect()["digest"]
            with Client(self.binary, project=path) as app:
                self.assertEqual(app.inspect()["digest"], digest)
                self.assertEqual(app.evaluate(cube), evaluated)
                app.modifier_apply(cube, modifier_id, target="render")
                self.assertEqual(len(app.object(cube)["mesh"]["vertices"]),
                                 evaluated["stats"]["vertices"])

    def test_mirror_modifier_bisects_merges_and_survives_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "mirror.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Mirror")
                source = app.object(cube)["mesh"]
                modifier_id = app.add_mirror(cube, axis="x", merge=True,
                                              clipping=True, bisect=True)
                evaluated = app.evaluate(cube)
                self.assertEqual(evaluated["stats"]["boundary_edges"], 0)
                self.assertEqual(evaluated["stats"]["vertices"], 12)
                self.assertEqual(app.object(cube)["mesh"], source)
                self.assertEqual(app.object(cube)["modifiers"][0]["type"], "mirror")
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.object(cube)["modifiers"][0]["data"]["id"], modifier_id)
                self.assertEqual(reopened.evaluate(cube)["stats"], evaluated["stats"])

    def test_array_modifier_duplicates_with_offsets_and_survives_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "array.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Array")
                source = app.object(cube)["mesh"]
                modifier_id = app.add_array(cube, count=3, offset=[2.5, 0.0, 0.0])
                evaluated = app.evaluate(cube)
                self.assertEqual(evaluated["stats"]["vertices"], 24)
                self.assertEqual(evaluated["stats"]["faces"], 18)
                self.assertEqual(evaluated["stats"]["boundary_edges"], 0)
                self.assertEqual(app.object(cube)["mesh"], source)
                self.assertEqual(app.object(cube)["modifiers"][0]["type"], "array")
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.object(cube)["modifiers"][0]["data"]["id"], modifier_id)
                self.assertEqual(reopened.evaluate(cube)["stats"], evaluated["stats"])

    def test_solidify_modifier_closes_boundary_and_survives_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "solidify.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Solidify")
                app.delete_faces(cube, [9])
                self.assertEqual(app.evaluate(cube)["stats"]["boundary_edges"], 4)
                modifier_id = app.add_solidify(cube, thickness=0.2, offset=0.0)
                evaluated = app.evaluate(cube)
                self.assertEqual(evaluated["stats"]["boundary_edges"], 0)
                self.assertEqual(evaluated["stats"]["vertices"], 16)
                self.assertEqual(app.object(cube)["modifiers"][0]["type"], "solidify")
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.object(cube)["modifiers"][0]["data"]["id"], modifier_id)
                self.assertEqual(reopened.evaluate(cube)["stats"], evaluated["stats"])

    def test_subdivision_modifier_evaluates_separate_viewport_and_render_levels(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "subdivision.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Subdivision")
                source = app.object(cube)["mesh"]
                modifier_id = app.add_subdivision(cube, levels=1, render_levels=2)
                viewport = app.evaluate(cube, target="viewport")
                render = app.evaluate(cube, target="render")
                self.assertEqual((viewport["stats"]["vertices"], viewport["stats"]["faces"]), (26, 24))
                self.assertEqual((render["stats"]["vertices"], render["stats"]["faces"]), (98, 96))
                self.assertEqual(viewport["stats"]["boundary_edges"], 0)
                self.assertEqual(app.object(cube)["mesh"], source)
                self.assertEqual(app.object(cube)["modifiers"][0]["type"], "subdivision")
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.object(cube)["modifiers"][0]["data"]["id"], modifier_id)
                self.assertEqual(reopened.evaluate(cube, target="render")["stats"], render["stats"])

    def test_weighted_normal_modifier_survives_reopen_and_changes_corner_normals(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "weighted.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Weighted Normal")
                modifier_id = app.add_weighted_normal(cube, strength=1.0)
                evaluated = app.evaluate(cube)
                self.assertTrue(evaluated["mesh"]["corner_normals"])
                self.assertEqual(app.object(cube)["modifiers"][0]["type"], "weighted_normal")
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.object(cube)["modifiers"][0]["data"]["id"], modifier_id)
                self.assertTrue(reopened.evaluate(cube)["mesh"]["corner_normals"])

    def setUp(self):
        self.binary = os.environ.get("EZEE_BINARY", str(
            Path(__file__).resolve().parents[2] / "target" / "debug" /
            ("ezee.exe" if os.name == "nt" else "ezee")))

    def test_python_drives_the_real_rust_process(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "test.ezee"
            with Client(self.binary) as app:
                obj = app.create_cube("Python")
                cap = app.inset(obj, [10], .2)
                app.extrude(obj, cap, .4)
                original = app.inspect()
                app.undo()
                app.redo()
                self.assertEqual(original["digest"], app.inspect()["digest"])
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(original["digest"], reopened.inspect()["digest"])
                self.assertEqual(reopened.inspect()["objects"][0]["mesh"]["boundary_edges"], 0)

    def test_loop_cut_discovery_mappings_selection_and_history(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "loop.ezee"
            with Client(self.binary) as app:
                obj = app.create_cube("Cut cube")
                entries = app.edges(obj)
                self.assertEqual(len(entries), 12)
                seed = next(e["edge"] for e in entries if e["edge"] == {"from": 1, "to": 2})
                app.select_edges(obj, [seed])
                original = app.inspect()
                change = app.loop_cut(obj, seed, .25)
                self.assertEqual(len(change["split_edges"]), 4)
                self.assertEqual(len(change["face_remap"]), 4)
                edited = app.inspect()
                self.assertEqual(edited["selection"]["edges"], change["selected_edges"])
                self.assertEqual(edited["objects"][0]["mesh"]["boundary_edges"], 0)
                for split in change["split_edges"]:
                    self.assertIn("replacements", split)
                with self.assertRaises(EzeeError) as error:
                    app.loop_cut(obj, seed)
                self.assertEqual(error.exception.code, "edge_not_found")
                self.assertEqual(app.inspect(), edited)
                app.undo()
                self.assertEqual(app.inspect()["digest"], original["digest"])
                app.redo()
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], edited["digest"])
                self.assertEqual(len(reopened.edges(obj)), 20)

    def test_stale_revision_is_an_error_and_dry_run_does_not_commit(self):
        with Client(self.binary) as app:
            obj = app.create_cube()
            before = app.inspect()
            app.batch([{"command": "scene.delete", "args": {"object_id": obj}}], dry_run=True)
            self.assertEqual(before, app.inspect())
            with self.assertRaises(EzeeError) as caught:
                app.request("command.execute", {
                    "project_id": app.project_id, "expected_revision": 0,
                    "commands": [{"command": "scene.delete", "args": {"object_id": obj}}],
                })
            self.assertEqual(caught.exception.code, "revision_conflict")

    def test_bevel_modifier_evaluation_visibility_stack_and_apply(self):
        with Client(self.binary) as app:
            obj = app.create_cube("Modifier cube")
            source = app.object(obj)
            self.assertEqual(len(source["mesh"]["vertices"]), 8)

            first = app.add_bevel(obj, 0.2)
            self.assertEqual(app.evaluate(obj)["stats"]["vertices"], 24)
            self.assertEqual(len(app.object(obj)["mesh"]["vertices"]), 8)

            modifier = app.object(obj)["modifiers"][0]
            modifier["data"]["enabled"] = False
            app.modifier_set(obj, modifier)
            self.assertEqual(app.evaluate(obj)["stats"]["vertices"], 8)

            small = app.add_bevel(obj, .01, name="Reorder test")
            app.modifier_move(obj, first, 1)
            self.assertEqual([m["data"]["id"] for m in app.object(obj)["modifiers"]], [small, first])
            app.modifier_move(obj, first, 0)
            app.modifier_remove(obj, small)

            modifier["data"]["enabled"] = True
            modifier["data"]["show_viewport"] = False
            modifier["data"]["show_render"] = True
            app.modifier_set(obj, modifier)
            self.assertEqual(app.evaluate(obj, "viewport")["stats"]["vertices"], 8)
            self.assertEqual(app.evaluate(obj, "render")["stats"]["vertices"], 24)

            modifier["data"]["show_render"] = False
            app.modifier_set(obj, modifier)
            self.assertEqual(app.evaluate(obj, "render")["stats"]["vertices"], 8)
            modifier["data"]["show_render"] = True
            app.modifier_set(obj, modifier)

            second = app.add_bevel(obj, 0.01, name="Small")
            before = app.inspect()
            with self.assertRaises(EzeeError) as error:
                app.modifier_move(obj, second, 0)
            self.assertEqual(error.exception.code, "modifier_evaluation_failed")
            self.assertEqual(app.inspect(), before)

            app.modifier_remove(obj, second)
            applied = app.modifier_apply(obj, first, "render")
            self.assertEqual(applied["mesh"]["vertices"], 24)
            self.assertEqual(app.object(obj)["modifiers"], [])
            self.assertEqual(len(app.object(obj)["mesh"]["vertices"]), 24)

            with self.assertRaises(EzeeError) as error:
                app.add_bevel(obj, 100.0)
            self.assertEqual(error.exception.code, "modifier_evaluation_failed")
            self.assertEqual(len(app.object(obj)["mesh"]["vertices"]), 24)

    def test_modifier_dry_run_rollback_save_reopen_and_direct_bevel(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "modifiers.ezee"
            with Client(self.binary) as app:
                obj = app.create_cube()
                add = {"command": "modifier.add_bevel", "args": {
                    "object_id": obj, "name": "Chamfer", "width": .2,
                    "segments": 1, "profile": .5,
                }}
                before = app.inspect()
                predicted = app.batch([add], dry_run=True)
                self.assertEqual(app.inspect(), before)
                with self.assertRaises(EzeeError) as error:
                    app.batch([add, {"command": "modifier.add_bevel", "args": {
                        **add["args"], "width": 100.,
                    }}])
                self.assertEqual(error.exception.code, "modifier_evaluation_failed")
                self.assertEqual(app.inspect(), before)
                actual = app.batch([add])
                self.assertEqual(actual["results"], predicted["results"])
                evaluated = app.evaluate(obj)
                digest = app.inspect()["digest"]
                app.undo()
                self.assertEqual(app.inspect()["digest"], before["digest"])
                app.redo()
                self.assertEqual(app.inspect()["digest"], digest)
                app.save(path)
            with Client(self.binary, project=path) as app:
                self.assertEqual(app.inspect()["schema_version"], 22)
                self.assertEqual(app.inspect()["digest"], digest)
                self.assertEqual(app.evaluate(obj), evaluated)
                self.assertEqual(len(app.object(obj)["modifiers"]), 1)
                app.modifier_remove(obj, actual["results"][0]["data"]["modifier_id"])
                change = app.bevel(obj, .2)["change"]
                self.assertEqual(len(change["created_faces"]), 26)
                self.assertEqual(len(app.object(obj)["mesh"]["vertices"]), 24)

    def test_shared_pbr_material_edit_rename_users_and_safe_remove(self):
        with Client(self.binary) as app:
            first = app.create_cube("First")
            second = app.create_cube("Second")
            material = {
                "name": "Paint", "base_color": [0.1, 0.2, 0.3, 1.0],
                "metallic": 0.4, "roughness": 0.25,
                "emission_color": [0.01, 0.02, 0.03],
                "emission_strength": 2.0, "ambient_occlusion": 0.7,
            }
            app.create_material(material)
            app.assign_material(first, "Paint")
            app.assign_material(second, "Paint")
            read = app.material("Paint")
            self.assertEqual(read["object_ids"], [first, second])
            material["name"] = "Paint Updated"
            material["roughness"] = 0.8
            changed = app.set_material("Paint", material)
            self.assertEqual(changed["object_ids"], [first, second])
            self.assertEqual(app.object(first)["material"], "Paint Updated")
            with self.assertRaises(EzeeError) as error:
                app.remove_material("Paint Updated")
            self.assertEqual(error.exception.code, "invalid_argument")
            app.unassign_material(first)
            app.remove_material("Paint Updated", unassign=True)
            self.assertEqual(app.inspect()["materials"], {})

    def test_animation_commands_evaluate_and_save_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "animation.ezee"
            with Client(self.binary) as app:
                obj = app.create_cube("Animated")
                app.set_transform_keyframe(obj, 0.0, {
                    "translation": [0.0, 0.0, 0.0],
                    "rotation_degrees": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.0, 1.0],
                })
                app.set_transform_keyframe(obj, 10.0, {
                    "translation": [10.0, 2.0, 0.0],
                    "rotation_degrees": [0.0, 90.0, 0.0],
                    "scale": [2.0, 2.0, 2.0],
                })
                app.set_frame(5.0)
                transform = app.object(obj)["transform"]
                self.assertEqual(transform["translation"], [0.0, 0.0, 0.0])
                evaluated = app.evaluate(obj, frame=5.0)
                self.assertEqual(evaluated["frame"], 5.0)
                shape = app.add_shape_key(obj, "Lift")
                app.set_shape_key_vertices(obj, shape, [{
                    "vertex_id": 7, "position": [1.0, 1.0, 2.0],
                }])
                app.set_shape_key_keyframe(obj, shape, 0.0, 0.0)
                app.set_shape_key_keyframe(obj, shape, 10.0, 1.0)
                shaped = app.evaluate(obj, frame=5.0)
                vertex = next(v for v in shaped["mesh"]["vertices"] if v["id"] == 7)
                self.assertAlmostEqual(vertex["position"][2], 1.5, places=5)
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.inspect()["schema_version"], 22)
                self.assertEqual(reopened.inspect()["current_frame"], 5.0)
                self.assertEqual(reopened.inspect()["animation_settings"]["frame_rate"], 24.0)
                self.assertEqual(reopened.evaluate(1, frame=5.0)["frame"], 5.0)

    def test_component_selection_helpers_rollback_history_and_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "component-selection.ezee"
            with Client(self.binary) as app:
                cube = app.create_cube("Selection helpers")
                source = app.object(cube)["mesh"]
                cube.modify_component_selection("vertex", "grow", seeds={"vertices": [1]})
                self.assertEqual(len(app.inspect()["selection"]["vertices"]), 4)
                app.modify_component_selection(cube, "vertex", "linked", seeds={"vertices": [1]})
                self.assertEqual(app.inspect()["selection"]["vertices"], list(range(1, 9)))
                app.commands.selection_modify_components(
                    object_id=cube, mode="edge", operation="ring",
                    seeds={"edges": [{"from": 1, "to": 2}]},
                )
                ring = app.inspect()["selection"]
                self.assertEqual(len(ring["edges"]), 4)
                before = app.inspect()
                with self.assertRaises(EzeeError):
                    cube.modify_component_selection("edge", "ring", seeds={"edges": [
                        {"from": 1, "to": 2}, {"from": 2, "to": 1},
                    ]})
                self.assertEqual(app.inspect(), before)
                app.modify_component_selection(cube, "face", "all")
                self.assertEqual(len(app.inspect()["selection"]["faces"]), 6)
                app.undo()
                self.assertEqual(app.inspect()["selection"], ring)
                app.redo()
                self.assertEqual(app.object(cube)["mesh"], source)
                app.save(path)
                digest = app.inspect()["digest"]
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], digest)
                self.assertEqual(len(reopened.inspect()["selection"]["faces"]), 6)

    def test_fill_and_triangulate_helpers_preserve_rollback_history_and_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "repair.ezee"
            with Client(self.binary) as app:
                box = app.create_cube("Repair")
                app.delete_faces(box, [10])
                app.uv_box_project(box)
                source = app.object(box)["mesh"]
                edges = [e["edge"] for e in app.edges(box) if len(e["faces"]) == 1]
                before = app.inspect()
                with self.assertRaises(EzeeError):
                    box.fill_holes(edges[:3])
                self.assertEqual(app.inspect(), before)
                cap = box.fill_holes(edges)["change"]["created_faces"]
                self.assertEqual(len(cap), 1)
                self.assertEqual(app.object(box)["mesh"]["vertices"], source["vertices"])
                self.assertEqual(app.evaluate(box)["stats"]["boundary_edges"], 0)
                filled = app.inspect()["digest"]
                result = box.triangulate_faces(cap)
                self.assertEqual(len(result["change"]["created_faces"]), 2)
                triangulated = app.inspect()["digest"]
                app.undo()
                self.assertEqual(app.inspect()["digest"], filled)
                app.redo()
                self.assertEqual(app.inspect()["digest"], triangulated)
                app.save(path)
            with Client(self.binary, project=path) as reopened:
                self.assertEqual(reopened.inspect()["digest"], triangulated)
                self.assertEqual(reopened.evaluate(1)["stats"]["boundary_edges"], 0)

    def test_component_selection_and_deletion(self):
        with Client(self.binary) as app:
            obj = app.create_cube("Delete components")
            app.select_vertices(obj, [1])
            self.assertEqual(app.inspect()["selection"]["vertices"], [1])
            change = app.delete_vertices(obj, [1])
            self.assertGreaterEqual(len(change["change"]["removed_faces"]), 3)
            self.assertNotIn(1, [v["id"] for v in app.object(obj)["mesh"]["vertices"]])

            obj = app.create_cube("Delete face")
            change = app.delete_faces(obj, [10])
            self.assertEqual(change["change"]["removed_faces"], [10])
            self.assertEqual(len(app.object(obj)["mesh"]["faces"]), 5)

    def test_selected_edge_bevel_is_available_through_python(self):
        with Client(self.binary) as app:
            obj = app.create_cube("Selected bevel")
            change = app.bevel_edges(obj, [{"from": 1, "to": 2}], 0.2)
            self.assertEqual(len(change["change"]["created_vertices"]), 4)
            self.assertEqual(len(app.object(obj)["mesh"]["faces"]), 7)
            self.assertEqual(
                app.inspect()["objects"][-1]["mesh"]["boundary_edges"], 0
            )

    def test_selected_vertex_bevel_is_available_through_python(self):
        with Client(self.binary) as app:
            obj = app.create_cube("Selected vertex bevel")
            change = app.bevel_vertices(obj, [1], 0.2)
            self.assertEqual(len(change["change"]["created_vertices"]), 3)
            self.assertEqual(len(change["change"]["selected_faces"]), 1)
            self.assertEqual(len(app.object(obj)["mesh"]["faces"]), 7)
            self.assertEqual(
                app.inspect()["objects"][-1]["mesh"]["boundary_edges"], 0
            )


if __name__ == "__main__":
    unittest.main()

