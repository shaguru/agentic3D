use ezee_core::{
    Command, ComponentId, ComponentTargets, EdgeRef, ObjectId, Scene, Transform, TransformSpace,
};
use serde_json::{json, Value};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "validation contract".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn edit() -> Command {
    Command::TransformComponents {
        object_id: ObjectId(1),
        targets: ComponentTargets {
            vertices: vec![ComponentId(5)],
            ..Default::default()
        },
        transform: Transform {
            translation: [0.0, 0.0, 0.01],
            ..Default::default()
        },
        space: TransformSpace::Local,
        pivot: None,
    }
}

fn assert_transform_rejected_without_changes(scene: &mut Scene) {
    let before = serde_json::to_value(&*scene).unwrap();
    let history_before = (scene.can_undo(), scene.can_redo());
    assert!(scene.execute(edit()).is_err());
    assert_eq!(serde_json::to_value(&*scene).unwrap(), before);
    assert_eq!((scene.can_undo(), scene.can_redo()), history_before);
}

#[test]
fn component_transform_does_not_admit_unrelated_invalid_mesh_data() {
    let original = serde_json::to_value(cube()).unwrap();
    let corruptions: [(&str, Value); 4] = [
        (
            "/contents/objects/1/mesh/faces/0/vertices/0",
            json!(999_999_u64),
        ),
        ("/contents/objects/1/mesh/vertices/0/id", json!(2)),
        ("/contents/objects/1/mesh/next_component_id", json!(1)),
        ("/contents/objects/1/mesh/faces/0/vertices/1", json!(1_u64)),
    ];
    for (pointer, invalid) in corruptions {
        let mut value = original.clone();
        *value.pointer_mut(pointer).unwrap() = invalid;
        let scene: Scene = serde_json::from_value(value).unwrap();
        assert!(
            scene.validate().is_err(),
            "fixture must be invalid: {pointer}"
        );
        // Computing a digest or cloning a Scene is not evidence that its mesh
        // was fully validated. Neither may enable a trusted position-only path.
        scene.digest().unwrap();
        let mut scene = scene.clone();
        let before = serde_json::to_value(&scene).unwrap();
        assert!(
            scene.execute(edit()).is_err(),
            "invalid pre-existing mesh: {pointer}"
        );
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert!(!scene.can_undo());
        assert!(!scene.can_redo());
    }
}

#[test]
fn retained_uv_validation_is_required_after_deserialization() {
    let mut value = serde_json::to_value(cube()).unwrap();
    // A position edit retains UVs, including UVs on the opposite cube face.
    value["contents"]["objects"]["1"]["mesh"]["uv0"] = json!({"9": [[0.0, 0.0]]});
    let mut scene: Scene = serde_json::from_value(value).unwrap();
    assert!(scene.validate().is_err());
    assert_transform_rejected_without_changes(&mut scene);
}

#[test]
fn undo_restoring_an_untrusted_mesh_cannot_enable_position_only_validation() {
    let mut value = serde_json::to_value(cube()).unwrap();
    value["contents"]["objects"]["1"]["mesh"]["faces"][0]["vertices"][0] = json!(999_999_u64);
    let mut scene: Scene = serde_json::from_value(value).unwrap();

    // Deleting the malformed object creates a valid document, but undo may
    // restore the untrusted starting mesh. Validating the empty document must
    // not lend validation provenance to that restored mesh.
    scene
        .execute(Command::Delete {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene.validate().unwrap();
    scene.undo().unwrap();
    assert!(scene.can_redo());
    assert_transform_rejected_without_changes(&mut scene);

    scene.redo().unwrap();
    scene.validate().unwrap();
    scene.undo().unwrap();
    assert_transform_rejected_without_changes(&mut scene);
}

#[test]
fn editing_one_object_cannot_skip_another_objects_invalid_mesh() {
    let mut source = cube();
    source
        .execute(Command::CreateCube {
            name: "unrelated mesh".into(),
            size: 2.0,
        })
        .unwrap();
    let mut value = serde_json::to_value(source).unwrap();
    value["contents"]["objects"]["2"]["mesh"]["faces"][0]["vertices"][0] = json!(999_999_u64);
    let mut scene: Scene = serde_json::from_value(value).unwrap();
    assert!(scene.validate().is_err());
    scene.digest().unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene.preview_commands(vec![edit()]).is_err());
    assert!(scene
        .execute_batch(scene.project_id, scene.revision, vec![edit()], true)
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_transform_rejected_without_changes(&mut scene);
}

#[test]
fn scene_position_edits_match_the_full_object_validation_contract() {
    for deserialize in [false, true] {
        for targets in [
            ComponentTargets {
                vertices: vec![ComponentId(1)],
                ..Default::default()
            },
            ComponentTargets {
                vertices: vec![
                    ComponentId(5),
                    ComponentId(6),
                    ComponentId(7),
                    ComponentId(8),
                ],
                ..Default::default()
            },
            ComponentTargets {
                edges: vec![EdgeRef::new(ComponentId(5), ComponentId(6)).unwrap()],
                ..Default::default()
            },
            ComponentTargets {
                faces: vec![ComponentId(10)],
                ..Default::default()
            },
        ] {
            let mut transforms: Vec<_> = [-2.0, -0.1, -0.0, 0.2, 2.0]
                .into_iter()
                .map(|offset| Transform {
                    translation: [0.0, 0.0, offset],
                    ..Default::default()
                })
                .collect();
            transforms.extend([
                Transform {
                    rotation_degrees: [0.0, 0.0, 10.0],
                    ..Default::default()
                },
                Transform {
                    scale: [0.8, 1.1, 0.5],
                    ..Default::default()
                },
            ]);
            for transform in transforms {
                let mut scene = cube();
                if deserialize {
                    scene = serde_json::from_value(serde_json::to_value(&scene).unwrap()).unwrap();
                }
                let mut public_object = scene.object(ObjectId(1)).unwrap().clone();
                let expected = public_object.transform_components(
                    &targets,
                    &transform,
                    TransformSpace::Local,
                    None,
                    scene.current_frame,
                );
                let before = serde_json::to_value(&scene).unwrap();
                let actual = scene.execute(Command::TransformComponents {
                    object_id: ObjectId(1),
                    targets: targets.clone(),
                    transform,
                    space: TransformSpace::Local,
                    pivot: None,
                });
                match (expected, actual) {
                    (Ok(_), Ok(_)) => {
                        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, public_object.mesh);
                        scene.validate().unwrap();
                    }
                    (Err(expected), Err(actual)) => {
                        assert_eq!(actual.to_string(), expected.to_string());
                        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
                    }
                    (expected, actual) => {
                        panic!("full/Scene validation disagree: {expected:?} / {actual:?}")
                    }
                }
            }
        }
    }
}
