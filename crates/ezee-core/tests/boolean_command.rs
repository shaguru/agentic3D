use ezee_core::{
    Command, CommandResult, ComponentId, ComponentTargets, EzeeError, ObjectId, Scene, Transform,
};
use serde_json::json;

fn create_pair() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Boolean target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "Boolean operand".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn move_operand(scene: &mut Scene, x: f32) {
    scene
        .execute(Command::TransformComponents {
            object_id: ObjectId(2),
            targets: ComponentTargets {
                vertices: (1..=8).map(ComponentId).collect(),
                ..Default::default()
            },
            transform: Transform {
                translation: [x, 0.0, 0.0],
                ..Default::default()
            },
            space: ezee_core::TransformSpace::Local,
            pivot: None,
        })
        .unwrap();
}

#[test]
fn command_union_is_transactional_selection_aware_and_undoable() {
    let mut scene = create_pair();
    move_operand(&mut scene, 3.0);
    let before = scene.digest().unwrap();
    let execution = scene
        .execute(Command::BooleanUnionDisjoint {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(2),
        })
        .unwrap();
    assert_eq!(execution.changed_ids, vec![ObjectId(1), ObjectId(2)]);
    assert_eq!(scene.objects().len(), 1);
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.vertices.len(), 16);
    assert_eq!(scene.selection().active_object, Some(ObjectId(1)));
    assert!(scene.selection().vertices.is_empty());
    assert!(matches!(
        execution.results.as_slice(),
        [CommandResult::BooleanUnionApplied {
            target_object_id: ObjectId(1),
            removed_object_id: ObjectId(2),
        }]
    ));

    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    assert!(scene.object(ObjectId(2)).is_ok());
    scene.redo().unwrap();
    assert!(scene.object(ObjectId(2)).is_err());
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.vertices.len(), 16);
}

#[test]
fn command_union_serializes_in_registry_and_replays_after_save() {
    let command = Command::BooleanUnionDisjoint {
        target_object_id: ObjectId(1),
        operand_object_id: ObjectId(2),
    };
    assert_eq!(command.name(), "mesh.boolean_union_disjoint");
    assert_eq!(
        serde_json::to_value(&command).unwrap(),
        json!({"command":"mesh.boolean_union_disjoint","args":{"target_object_id":1,"operand_object_id":2}})
    );
    let descriptor =
        ezee_core::discover_commands(Some("mesh.boolean_union_disjoint"), false).unwrap();
    assert_eq!(
        descriptor["commands"][0]["name"],
        "mesh.boolean_union_disjoint"
    );
    assert_eq!(descriptor["commands"][0]["version"], 1);
    assert!(descriptor["commands"][0]["input_schema"].is_object());
    assert!(descriptor["commands"][0]["output_schema"]
        .to_string()
        .contains("BooleanUnionApplied"));

    let mut scene = create_pair();
    move_operand(&mut scene, 3.0);
    scene.execute(command).unwrap();
    let expected = scene.digest().unwrap();
    let journal = scene.command_log_file().unwrap();
    let replayed = journal.replay().unwrap();
    assert_eq!(replayed.digest().unwrap(), expected);
    assert_eq!(replayed.objects().len(), 1);
}

#[test]
fn command_union_rejects_missing_self_overlap_and_animated_inputs_atomically() {
    let mut stale = create_pair();
    move_operand(&mut stale, 3.0);
    let before = serde_json::to_vec(&stale).unwrap();
    let error = stale
        .execute_batch(
            stale.project_id,
            0,
            vec![Command::BooleanUnionDisjoint {
                target_object_id: ObjectId(1),
                operand_object_id: ObjectId(2),
            }],
            false,
        )
        .unwrap_err();
    assert!(matches!(error, EzeeError::RevisionConflict { .. }));
    assert_eq!(serde_json::to_vec(&stale).unwrap(), before);

    let mut missing = create_pair();
    let before = serde_json::to_vec(&missing).unwrap();
    let error = missing
        .execute(Command::BooleanUnionDisjoint {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(999),
        })
        .unwrap_err();
    assert!(matches!(error, EzeeError::ObjectNotFound(999)));
    assert_eq!(serde_json::to_vec(&missing).unwrap(), before);

    let mut overlap = create_pair();
    let before = serde_json::to_vec(&overlap).unwrap();
    let error = overlap
        .execute(Command::BooleanUnionDisjoint {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(2),
        })
        .unwrap_err();
    assert!(error.to_string().contains("rejects overlapping"));
    assert_eq!(serde_json::to_vec(&overlap).unwrap(), before);

    let mut animated = create_pair();
    move_operand(&mut animated, 3.0);
    animated
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: ezee_core::TransformKeyframe {
                frame: 1.0,
                transform: Transform::default(),
                interpolation: ezee_core::Interpolation::Linear,
            },
        })
        .unwrap();
    let before = serde_json::to_vec(&animated).unwrap();
    let error = animated
        .execute(Command::BooleanUnionDisjoint {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(2),
        })
        .unwrap_err();
    assert!(error
        .to_string()
        .contains("no modifiers, shape keys, or animation"));
    assert_eq!(serde_json::to_vec(&animated).unwrap(), before);
}
