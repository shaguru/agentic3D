use ezee_core::{
    Command, ObjectId, ObjectSelectionOperation, ObjectTransformUpdate, Scene, Transform,
};

fn scene_with_three_objects() -> Scene {
    let mut scene = Scene::default();
    for name in ["One", "Two", "Three"] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size: 2.0,
            })
            .unwrap();
    }
    scene
}

#[test]
fn object_selection_is_sorted_and_supports_replace_add_subtract() {
    let mut scene = scene_with_three_objects();
    scene
        .execute(Command::SelectObjects {
            object_ids: vec![ObjectId(3), ObjectId(1)],
            operation: ObjectSelectionOperation::Replace,
            active_object: Some(ObjectId(1)),
        })
        .unwrap();
    assert_eq!(scene.selected_objects(), &[ObjectId(1), ObjectId(3)]);
    assert_eq!(scene.selection().active_object, Some(ObjectId(1)));

    scene
        .execute(Command::SelectObjects {
            object_ids: vec![ObjectId(2)],
            operation: ObjectSelectionOperation::Add,
            active_object: Some(ObjectId(2)),
        })
        .unwrap();
    assert_eq!(
        scene.selected_objects(),
        &[ObjectId(1), ObjectId(2), ObjectId(3)]
    );
    assert_eq!(scene.selection().active_object, Some(ObjectId(2)));

    scene
        .execute(Command::SelectObjects {
            object_ids: vec![ObjectId(1), ObjectId(3)],
            operation: ObjectSelectionOperation::Subtract,
            active_object: None,
        })
        .unwrap();
    assert_eq!(scene.selected_objects(), &[ObjectId(2)]);
    assert_eq!(scene.selection().active_object, Some(ObjectId(2)));
}

#[test]
fn object_selection_is_atomic_undoable_persisted_and_replayed() {
    let mut scene = scene_with_three_objects();
    let before = scene.summary().unwrap();
    assert!(scene
        .execute(Command::SelectObjects {
            object_ids: vec![ObjectId(1), ObjectId(99)],
            operation: ObjectSelectionOperation::Replace,
            active_object: Some(ObjectId(1)),
        })
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);

    scene
        .execute(Command::SelectObjects {
            object_ids: vec![ObjectId(1), ObjectId(3)],
            operation: ObjectSelectionOperation::Replace,
            active_object: Some(ObjectId(3)),
        })
        .unwrap();
    assert_eq!(scene.selected_objects(), &[ObjectId(1), ObjectId(3)]);
    scene.undo().unwrap();
    assert_eq!(scene.selected_objects(), &[ObjectId(3)]);
    scene.redo().unwrap();
    assert_eq!(scene.selected_objects(), &[ObjectId(1), ObjectId(3)]);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("multi-selection.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.selected_objects(), scene.selected_objects());
    assert_eq!(reopened.selection().active_object, Some(ObjectId(3)));

    let journal = scene.command_log_file().unwrap();
    let replay = journal.replay().unwrap();
    assert_eq!(replay.selected_objects(), scene.selected_objects());
    assert_eq!(replay.digest().unwrap(), scene.digest().unwrap());
}

#[test]
fn legacy_single_active_selection_promotes_on_save_and_open() {
    let mut scene = scene_with_three_objects();
    scene
        .execute(Command::SelectObject { id: ObjectId(2) })
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("legacy-selection.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.selected_objects(), &[ObjectId(2)]);
}

#[test]
fn multi_object_transform_sets_final_trs_atomically_and_preserves_focus() {
    let mut scene = scene_with_three_objects();
    scene
        .execute(Command::SelectObjects {
            object_ids: vec![ObjectId(3), ObjectId(1)],
            operation: ObjectSelectionOperation::Replace,
            active_object: Some(ObjectId(3)),
        })
        .unwrap();
    let selection = scene.selection().clone();
    let before = scene.digest().unwrap();
    scene
        .execute(Command::TransformObjects {
            updates: vec![
                ObjectTransformUpdate {
                    object_id: ObjectId(3),
                    transform: Transform {
                        translation: [3.0, 0.0, 0.0],
                        rotation_degrees: [0.0, 20.0, 0.0],
                        scale: [1.5, 1.0, 1.0],
                    },
                },
                ObjectTransformUpdate {
                    object_id: ObjectId(1),
                    transform: Transform {
                        translation: [-2.0, 1.0, 0.0],
                        rotation_degrees: [0.0, 0.0, -15.0],
                        scale: [1.0, 2.0, 1.0],
                    },
                },
            ],
        })
        .unwrap();
    assert_eq!(scene.selected_objects(), &[ObjectId(1), ObjectId(3)]);
    assert_eq!(scene.selection(), &selection);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().transform.translation,
        [-2.0, 1.0, 0.0]
    );
    assert_eq!(
        scene
            .object(ObjectId(3))
            .unwrap()
            .transform
            .rotation_degrees,
        [0.0, 20.0, 0.0]
    );
    assert_ne!(scene.digest().unwrap(), before);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    let expected = scene.digest().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("multi-transform.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), expected);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        expected
    );
}

#[test]
fn multi_object_transform_rejects_duplicates_missing_objects_and_invalid_trs_atomically() {
    let mut scene = scene_with_three_objects();
    let before = scene.summary().unwrap();
    let update = |id, translation| ObjectTransformUpdate {
        object_id: ObjectId(id),
        transform: Transform {
            translation,
            ..Transform::default()
        },
    };
    for updates in [
        vec![update(1, [1.0, 0.0, 0.0]), update(1, [2.0, 0.0, 0.0])],
        vec![update(1, [1.0, 0.0, 0.0]), update(99, [2.0, 0.0, 0.0])],
        vec![ObjectTransformUpdate {
            object_id: ObjectId(1),
            transform: Transform {
                scale: [0.0, 1.0, 1.0],
                ..Transform::default()
            },
        }],
    ] {
        assert!(scene
            .execute(Command::TransformObjects { updates })
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
    }
}

#[test]
fn multi_object_transform_wire_contract_requires_explicit_updates() {
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "scene.transform_objects",
        "args": {
            "updates": [{
                "object_id": 1,
                "transform": {
                    "translation": [1.0, 0.0, 0.0],
                    "rotation_degrees": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.0, 1.0]
                }
            }]
        }
    }))
    .unwrap();
    assert!(matches!(command, Command::TransformObjects { updates } if updates.len() == 1));
    let entry = ezee_core::discover_commands(Some("scene.transform_objects"), false).unwrap()
        ["commands"][0]
        .clone();
    assert_eq!(
        entry["input_schema"]["required"],
        serde_json::json!(["updates"])
    );
    assert!(serde_json::from_value::<Command>(serde_json::json!({
        "command": "scene.transform_objects",
        "args": {}
    }))
    .is_err());
}
