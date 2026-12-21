//! Independent standard morph fixtures; no EZEE exporter creates the inputs.
use ezee_core::{
    Command, ComponentId, EvaluationTarget, Interpolation, ObjectId, Scene, ShapeKeyBlendMode,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

struct Fixture {
    root: Value,
    bytes: Vec<u8>,
}

impl Fixture {
    fn new(interpolation: &str) -> Self {
        let mut fixture = Self {
            root: json!({
                "asset":{"version":"2.0"}, "scene":0, "scenes":[{"nodes":[0]}],
                "nodes":[{"name":"Editable morph","mesh":0,"weights":[0.25,0.5]}],
                "meshes":[{"weights":[0.2,0.8],"extras":{"targetNames":["Lift","Lean"]},
                    "primitives":[{"attributes":{"POSITION":0},"targets":[{"POSITION":1},{"POSITION":2}]}]}],
                "buffers":[{}],"bufferViews":[],"accessors":[],
                "animations":[{"samplers":[
                    {"input":3,"output":4,"interpolation":interpolation},
                    {"input":3,"output":5,"interpolation":"LINEAR"}],
                    "channels":[{"sampler":0,"target":{"node":0,"path":"weights"}},
                                {"sampler":1,"target":{"node":0,"path":"translation"}}]}],
                "extras":{"ezee_frame_rate":24}
            }),
            bytes: Vec::new(),
        };
        fixture.floats(&[0., 0., 0., 2., 0., 0., 0., 2., 0.], 3);
        fixture.floats(&[0., 0., 0., 0., 0., 0., 0., 0., 1.], 3);
        fixture.floats(&[0., 0., 0., 0., 0., 0., 0.5, 0., 0.5], 3);
        fixture.floats(&[0., 0.5, 1.], 1);
        fixture.floats(&[0., 0., 0.5, 0.5, 1.25, -0.5], 1);
        fixture.floats(&[0., 0., 0., 1., 0., 0., 2., 0., 0.], 3);
        fixture
    }

    fn floats(&mut self, values: &[f32], components: usize) -> usize {
        let index = self.root["accessors"].as_array().unwrap().len();
        let offset = self.bytes.len();
        self.bytes
            .extend(values.iter().flat_map(|value| value.to_le_bytes()));
        self.root["bufferViews"]
            .as_array_mut()
            .unwrap()
            .push(json!({"buffer":0,"byteOffset":offset,"byteLength":values.len()*4}));
        self.root["accessors"].as_array_mut().unwrap().push(json!({"bufferView":index,"componentType":5126,"count":values.len()/components,"type":if components==1 {"SCALAR"} else {"VEC3"}}));
        index
    }

    fn write(&mut self, path: &Path) {
        self.root["buffers"][0] = json!({"byteLength":self.bytes.len()});
        if path.extension().unwrap() == "glb" {
            let mut json = serde_json::to_vec(&self.root).unwrap();
            while json.len() % 4 != 0 {
                json.push(b' ');
            }
            let mut binary = self.bytes.clone();
            while binary.len() % 4 != 0 {
                binary.push(0);
            }
            let length = 12 + 8 + json.len() + 8 + binary.len();
            let mut bytes = Vec::from(*b"glTF");
            bytes.extend_from_slice(&2u32.to_le_bytes());
            bytes.extend_from_slice(&(length as u32).to_le_bytes());
            bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&0x4e4f534au32.to_le_bytes());
            bytes.extend(json);
            bytes.extend_from_slice(&(binary.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&0x004e4942u32.to_le_bytes());
            bytes.extend(binary);
            fs::write(path, bytes).unwrap();
        } else {
            let bin = path.with_extension("bin");
            self.root["buffers"][0]["uri"] = json!(bin.file_name().unwrap().to_str().unwrap());
            fs::write(bin, &self.bytes).unwrap();
            fs::write(path, serde_json::to_vec(&self.root).unwrap()).unwrap();
        }
    }
}

fn position(scene: &Scene, frame: f32) -> [f32; 3] {
    scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate_at(EvaluationTarget::Render, frame)
        .unwrap()
        .vertex(ComponentId(3))
        .unwrap()
        .position
}

fn close(actual: [f32; 3], expected: [f32; 3]) {
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!((actual - expected).abs() < 1e-5, "{actual} != {expected}");
    }
}

fn state(scene: &Scene) -> Value {
    json!({"scene":scene,"log":scene.command_log_file().unwrap(),"undo":scene.can_undo(),"redo":scene.can_redo()})
}

#[test]
fn gltf_and_glb_import_overlapping_signed_morphs_with_independent_trs_interpolation() {
    let dir = tempfile::tempdir().unwrap();
    for suffix in ["gltf", "glb"] {
        for interpolation in ["LINEAR", "STEP"] {
            let mut fixture = Fixture::new(interpolation);
            let path = dir.path().join(format!("{interpolation}.{suffix}"));
            fixture.write(&path);
            let mut scene = Scene::default();
            let report = scene.import_gltf(&path).unwrap();
            assert_eq!(report.object_count, 1);
            let object = scene.object(ObjectId(1)).unwrap();
            assert_eq!(
                object
                    .shape_keys
                    .iter()
                    .map(|shape| shape.name.as_str())
                    .collect::<Vec<_>>(),
                vec!["Lift", "Lean"]
            );
            assert!(object
                .shape_keys
                .iter()
                .all(|shape| shape.blend_mode == ShapeKeyBlendMode::Additive));
            assert_eq!(object.shape_keys[0].default_weight, 0.25);
            assert_eq!(object.shape_keys[1].default_weight, 0.5);
            close(position(&scene, 0.), [0., 2., 0.]);
            close(position(&scene, 12.), [0.25, 2., 0.75]);
            close(position(&scene, 24.), [-0.25, 2., 1.]);
            close(
                position(&scene, 6.),
                if interpolation == "LINEAR" {
                    [0.125, 2., 0.375]
                } else {
                    [0., 2., 0.]
                },
            );
            close(
                position(&scene, 18.),
                if interpolation == "LINEAR" {
                    [0., 2., 0.875]
                } else {
                    [0.25, 2., 0.75]
                },
            );
            assert!((object.transform_at(6.).unwrap().translation[0] - 0.5).abs() < 1e-5);
        }
    }
}

#[test]
fn node_defaults_override_mesh_defaults_and_unkeyed_values_remain_editable() {
    let dir = tempfile::tempdir().unwrap();
    for node_override in [true, false] {
        let mut fixture = Fixture::new("LINEAR");
        fixture.root.as_object_mut().unwrap().remove("animations");
        if !node_override {
            fixture.root["nodes"][0]
                .as_object_mut()
                .unwrap()
                .remove("weights");
        }
        let path = dir.path().join("static.glb");
        fixture.write(&path);
        let mut scene = Scene::default();
        scene.import_gltf(&path).unwrap();
        close(
            position(&scene, 7.),
            if node_override {
                [0.25, 2., 0.5]
            } else {
                [0.4, 2., 0.6]
            },
        );
        let before = scene.digest().unwrap();
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: ezee_core::ShapeKeyId(1),
                frame: 0.,
                weight: 1.5,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: ezee_core::ShapeKeyId(2),
                frame: 0.,
                weight: -0.75,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
        close(position(&scene, 0.), [-0.375, 2., 1.125]);
        scene.undo().unwrap();
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
    }
}

#[test]
fn imported_targets_save_reopen_undo_and_replay_without_interchange_sources() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.glb");
    Fixture::new("LINEAR").write(&path);
    let mut scene = Scene::default();
    let before = scene.digest().unwrap();
    scene.import_gltf(&path).unwrap();
    let after = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), after);
    let project = dir.path().join("saved.ezee");
    scene.save(&project).unwrap();
    let journal = scene.command_log_file().unwrap();
    fs::remove_file(path).unwrap();
    let reopened = Scene::open(project).unwrap();
    let replayed = journal.replay().unwrap();
    for other in [&reopened, &replayed] {
        assert_eq!(other.digest().unwrap(), after);
        for frame in [0., 6., 12., 18., 24.] {
            assert_eq!(position(other, frame), position(&scene, frame));
        }
    }
}

#[test]
fn unsupported_and_malformed_morph_inputs_reject_atomically_with_redo_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Existing".into(),
            size: 2.,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "Redo".into(),
            size: 1.,
        })
        .unwrap();
    scene.undo().unwrap();
    let before = state(&scene);
    for case in 0..11 {
        let mut fixture = Fixture::new("LINEAR");
        match case {
            0 => fixture.root["meshes"][0]["primitives"][0]["targets"][0]["NORMAL"] = json!(1),
            1 => fixture.root["meshes"][0]["primitives"][0]["targets"][0]["TANGENT"] = json!(1),
            2 => {
                fixture.root["animations"][0]["samplers"][0]["interpolation"] = json!("CUBICSPLINE")
            }
            3 => fixture.root["nodes"][0]["weights"] = json!([0.5]),
            4 => fixture.root["accessors"][1]["count"] = json!(2),
            5 => fixture.root["accessors"][4]["count"] = json!(5),
            6 => fixture.root["accessors"][1]["normalized"] = json!(true),
            7 => fixture.root["accessors"][1]["sparse"] = json!({}),
            8 => fixture.root["animations"][0]["channels"]
                .as_array_mut()
                .unwrap()
                .push(json!({"sampler":0,"target":{"node":0,"path":"weights"}})),
            9 => fixture.root["meshes"][0]["extras"]["targetNames"] = json!(["wrong count"]),
            10 => fixture.root["meshes"][0]["primitives"][0]["targets"] = json!([]),
            _ => unreachable!(),
        }
        let path = dir.path().join(format!("invalid-{case}.gltf"));
        fixture.write(&path);
        assert!(scene.import_gltf(path).is_err(), "case {case}");
        assert_eq!(state(&scene), before, "case {case}");
    }
}

#[test]
fn additive_export_roundtrip_keeps_overlap_targets_and_tracks_editable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.glb");
    Fixture::new("LINEAR").write(&path);
    let mut scene = Scene::default();
    scene.import_gltf(path).unwrap();
    for suffix in ["gltf", "glb"] {
        let path = dir.path().join(format!("roundtrip.{suffix}"));
        let report = scene.export_gltf(&path).unwrap();
        assert!(
            !report
                .warnings
                .iter()
                .any(|warning| warning.contains("overlapping")),
            "{:?}",
            report.warnings
        );
        let mut imported = Scene::default();
        imported.import_gltf(path).unwrap();
        assert_eq!(imported.object(ObjectId(1)).unwrap().shape_keys.len(), 2);
        assert_eq!(
            imported.object(ObjectId(1)).unwrap().shape_keys[0].default_weight,
            0.25
        );
        assert_eq!(
            imported.object(ObjectId(1)).unwrap().shape_keys[1].default_weight,
            0.5
        );
        for frame in [0., 6., 12., 18., 24.] {
            close(position(&imported, frame), position(&scene, frame));
        }
    }
}

#[test]
fn amplified_tiny_delta_rejects_before_mutation_while_ordinary_roundoff_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let mut scene = Scene::default();
    let before = state(&scene);
    let mut fixture = Fixture::new("LINEAR");
    // Vertex 3 X basis=1, target delta=1e-8, weight=1e8: the intended result
    // changes by one, but an absolute f32 target would silently erase it.
    fixture.bytes[24..28].copy_from_slice(&1f32.to_le_bytes());
    fixture.bytes[60..64].copy_from_slice(&1e-8f32.to_le_bytes());
    fixture.root.as_object_mut().unwrap().remove("animations");
    fixture.root["nodes"][0]["weights"] = json!([1e8, 0.]);
    let path = dir.path().join("tiny.glb");
    fixture.write(&path);
    let error = scene.import_gltf(path).unwrap_err().to_string();
    assert!(error.contains("too small"), "{error}");
    assert_eq!(state(&scene), before);
    let mut fixture = Fixture::new("LINEAR");
    fixture.bytes[24..28].copy_from_slice(&1f32.to_le_bytes());
    fixture.bytes[60..64].copy_from_slice(&0.1f32.to_le_bytes());
    let path = dir.path().join("ordinary.glb");
    fixture.write(&path);
    scene.import_gltf(path).unwrap();
    assert!(position(&scene, 12.)[0] > 1.);
}

#[test]
fn shared_weight_accessor_expansion_rejects_before_repeated_materialization() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new("LINEAR");
    fixture.root["meshes"][0]["weights"] = json!(vec![0.; 64]);
    fixture.root["meshes"][0]["extras"]["targetNames"] =
        json!((0..64).map(|i| format!("Target {i}")).collect::<Vec<_>>());
    fixture.root["meshes"][0]["primitives"][0]["targets"] = json!(vec![json!({"POSITION":1}); 64]);
    fixture.root["nodes"] =
        json!([{"mesh":0,"weights":vec![0.;64]},{"mesh":0,"weights":vec![0.;64]}]);
    fixture.root["scenes"][0]["nodes"] = json!([0, 1]);
    let times = fixture.floats(&(0..10000).map(|i| i as f32 * 0.001).collect::<Vec<_>>(), 1);
    let weights = fixture.floats(&vec![0.; 640000], 1);
    fixture.root["animations"] = json!([{"samplers":[{"input":times,"output":weights}],"channels":[
        {"sampler":0,"target":{"node":0,"path":"weights"}},
        {"sampler":0,"target":{"node":1,"path":"weights"}}
    ]}]);
    let path = dir.path().join("shared.glb");
    fixture.write(&path);
    let mut scene = Scene::default();
    let before = state(&scene);
    let error = scene.import_gltf(path).unwrap_err().to_string();
    assert!(
        error.contains("aggregate morph weight-track budget"),
        "{error}"
    );
    assert_eq!(state(&scene), before);
}

#[test]
fn primitive_splits_and_shared_mesh_instances_keep_their_own_defaults_and_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::new("STEP");
    let primitive = fixture.root["meshes"][0]["primitives"][0].clone();
    fixture.root["meshes"][0]["primitives"]
        .as_array_mut()
        .unwrap()
        .push(primitive);
    fixture.root["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Static instance","mesh":0,"weights":[-0.5,1.5]}));
    fixture.root["scenes"][0]["nodes"] = json!([0, 1]);
    let path = dir.path().join("instances.gltf");
    fixture.write(&path);
    let mut scene = Scene::default();
    assert_eq!(scene.import_gltf(path).unwrap().object_count, 4);
    for id in [ObjectId(1), ObjectId(2)] {
        let object = scene.object(id).unwrap();
        assert_eq!(object.shape_keys[0].default_weight, 0.25);
        assert!(!object.shape_keys[0].keyframes.is_empty());
        close(
            object
                .evaluate_at(EvaluationTarget::Render, 24.)
                .unwrap()
                .vertex(ComponentId(3))
                .unwrap()
                .position,
            [-0.25, 2., 1.],
        );
    }
    for id in [ObjectId(3), ObjectId(4)] {
        let object = scene.object(id).unwrap();
        assert_eq!(object.shape_keys[0].default_weight, -0.5);
        assert!(object.shape_keys[0].keyframes.is_empty());
        close(
            object
                .evaluate_at(EvaluationTarget::Render, 24.)
                .unwrap()
                .vertex(ComponentId(3))
                .unwrap()
                .position,
            [0.75, 2., 0.25],
        );
    }
    // No defaults anywhere has the standard all-zero meaning.
    let mut fixture = Fixture::new("LINEAR");
    fixture.root.as_object_mut().unwrap().remove("animations");
    fixture.root["nodes"][0]
        .as_object_mut()
        .unwrap()
        .remove("weights");
    fixture.root["meshes"][0]
        .as_object_mut()
        .unwrap()
        .remove("weights");
    let path = dir.path().join("zero.glb");
    fixture.write(&path);
    let mut scene = Scene::default();
    scene.import_gltf(path).unwrap();
    close(position(&scene, 12.), [0., 2., 0.]);
}

#[test]
fn legacy_serialization_is_unchanged_and_mixed_blend_order_is_explicit() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Legacy".into(),
            size: 2.,
        })
        .unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Legacy".into(),
        })
        .unwrap();
    let legacy = scene.object(ObjectId(1)).unwrap().shape_keys[0].clone();
    let value = serde_json::to_value(&legacy).unwrap();
    assert!(value.get("blend_mode").is_none() && value.get("default_weight").is_none());
    let decoded: ezee_core::ShapeKey = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(decoded, legacy);
    assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    let log = scene.command_log_file().unwrap();
    assert_eq!(
        log.replay().unwrap().digest().unwrap(),
        scene.digest().unwrap()
    );
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Additive".into(),
        })
        .unwrap();
    let basis = scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .vertex(ComponentId(1))
        .unwrap()
        .position;
    let mut first = legacy;
    first.vertices = vec![ezee_core::ShapeKeyVertex {
        vertex_id: ComponentId(1),
        position: [basis[0], basis[1], basis[2] + 0.5],
    }];
    first.default_weight = 0.5;
    scene
        .execute(Command::SetShapeKey {
            object_id: ObjectId(1),
            shape_key: first,
        })
        .unwrap();
    let mut second = scene.object(ObjectId(1)).unwrap().shape_keys[1].clone();
    second.blend_mode = ShapeKeyBlendMode::Additive;
    second.default_weight = 0.5;
    second.vertices = vec![ezee_core::ShapeKeyVertex {
        vertex_id: ComponentId(1),
        position: [basis[0], basis[1], basis[2] + 0.5],
    }];
    scene
        .execute(Command::SetShapeKey {
            object_id: ObjectId(1),
            shape_key: second,
        })
        .unwrap();
    let evaluated = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .unwrap();
    assert!(
        (evaluated.vertex(ComponentId(1)).unwrap().position[2] - (basis[2] + 0.5)).abs() < 1e-6
    );
}
