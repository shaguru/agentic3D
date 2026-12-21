use ezee_core::{
    BooleanBoxOperation, Command, CommandResult, ComponentId, ComponentTargets, ObjectId, Scene,
    Transform, TransformSpace,
};

fn pair(offset: f32) -> Scene {
    let mut scene = Scene::default();
    for name in ["Target", "Operand"] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size: 2.0,
            })
            .unwrap();
    }
    scene
        .execute(Command::TransformComponents {
            object_id: ObjectId(2),
            targets: ComponentTargets {
                vertices: (1..=8).map(ComponentId).collect(),
                ..Default::default()
            },
            transform: Transform {
                translation: [offset, 0.0, 0.0],
                ..Default::default()
            },
            space: TransformSpace::Local,
            pivot: None,
        })
        .unwrap();
    scene
}

fn command(operation: BooleanBoxOperation) -> Command {
    Command::BooleanBoxes {
        target_object_id: ObjectId(1),
        operand_object_id: ObjectId(2),
        operation,
    }
}

#[test]
fn overlapping_box_operations_preserve_dry_run_history_save_and_journal_contracts() {
    for (operation, expected_volume) in [
        (BooleanBoxOperation::Union, 12.0),
        (BooleanBoxOperation::Intersection, 4.0),
        (BooleanBoxOperation::Difference, 4.0),
    ] {
        let mut scene = pair(1.0);
        let before = serde_json::to_vec(&scene).unwrap();
        let digest = scene.digest().unwrap();
        let journal = serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap();
        let preview = scene
            .execute_batch(
                scene.project_id,
                scene.revision,
                vec![command(operation)],
                true,
            )
            .unwrap();
        assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        let applied = scene.execute(command(operation)).unwrap();
        assert_eq!(
            serde_json::to_value(&preview.results).unwrap(),
            serde_json::to_value(&applied.results).unwrap()
        );
        assert_eq!(applied.changed_ids, vec![ObjectId(1), ObjectId(2)]);
        let CommandResult::BooleanBoxesApplied {
            mesh,
            tolerance,
            face_sources,
            ..
        } = &applied.results[0]
        else {
            panic!("wrong result")
        };
        assert!((mesh.volume - expected_volume).abs() < 1.0e-8);
        assert_eq!(mesh.boundary_edges, 0);
        assert!(tolerance.is_finite() && *tolerance > 0.0);
        assert_eq!(face_sources.len(), mesh.faces);
        assert_eq!(scene.objects().len(), 1);
        assert_eq!(scene.selection().active_object, Some(ObjectId(1)));
        assert!(scene.selection().vertices.is_empty());
        scene.validate().unwrap();
        let committed = scene.digest().unwrap();
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), digest);
        assert_eq!(scene.objects().len(), 2);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), committed);
        let replayed = scene.command_log_file().unwrap().replay().unwrap();
        assert_eq!(replayed.digest().unwrap(), committed);
        assert_eq!(
            serde_json::to_value(&replayed).unwrap(),
            serde_json::to_value(&scene).unwrap()
        );
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("boolean.ezee");
        scene.save(&path).unwrap();
        let reopened = Scene::open(path).unwrap();
        assert_eq!(reopened.digest().unwrap(), committed);
        reopened.validate().unwrap();
    }
}

#[test]
fn box_boolean_failure_after_valid_batch_prefix_preserves_redo_and_allocations() {
    let mut scene = pair(1.0);
    scene
        .execute(Command::CreateCube {
            name: "Undo branch".into(),
            size: 1.0,
        })
        .unwrap();
    scene.undo().unwrap();
    assert!(scene.can_redo());
    let before = serde_json::to_vec(&scene).unwrap();
    let journal = serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap();
    let failed = scene.execute_batch(
        scene.project_id,
        scene.revision,
        vec![
            Command::CreateCube {
                name: "Discarded prefix".into(),
                size: 1.0,
            },
            Command::BooleanBoxes {
                target_object_id: ObjectId(1),
                operand_object_id: ObjectId(1),
                operation: BooleanBoxOperation::Difference,
            },
        ],
        false,
    );
    assert!(failed.unwrap_err().to_string().contains("distinct objects"));
    assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene.can_redo());
    scene.redo().unwrap();
    assert_eq!(scene.object(ObjectId(3)).unwrap().name, "Undo branch");
}

#[test]
fn box_boolean_empty_contact_missing_and_transformed_inputs_reject_atomically() {
    for (offset, operation) in [
        (3.0, BooleanBoxOperation::Intersection),
        (2.0, BooleanBoxOperation::Union),
        (0.0, BooleanBoxOperation::Difference),
    ] {
        let mut scene = pair(offset);
        let before = serde_json::to_vec(&scene).unwrap();
        assert!(scene.execute(command(operation)).is_err());
        assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
    }
    let mut scene = pair(1.0);
    let before = serde_json::to_vec(&scene).unwrap();
    assert!(scene
        .execute(Command::BooleanBoxes {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(999),
            operation: BooleanBoxOperation::Union
        })
        .is_err());
    assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [1.0, 0.0, 0.0],
                ..Default::default()
            },
        })
        .unwrap();
    let before = serde_json::to_vec(&scene).unwrap();
    let error = scene
        .execute(command(BooleanBoxOperation::Union))
        .unwrap_err();
    assert!(error.to_string().contains("identity transforms"));
    assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
}

#[test]
fn box_boolean_registry_exposes_explicit_operation_and_provenance_contract() {
    let descriptor = ezee_core::discover_commands(Some("mesh.boolean_boxes"), true).unwrap();
    let entry = &descriptor["commands"][0];
    assert_eq!(entry["version"], 1);
    assert_eq!(entry["result"], "BooleanBoxesApplied");
    assert!(entry["input_schema"].to_string().contains("intersection"));
    assert!(entry["output_schema"]
        .to_string()
        .contains("source_face_id"));
    let wire = serde_json::to_value(command(BooleanBoxOperation::Difference)).unwrap();
    assert_eq!(wire["command"], "mesh.boolean_boxes");
    assert_eq!(wire["args"]["operation"], "difference");
}
