use ezee_core::{
    BevelModifier, Command, CommandResult, ComponentId, EvaluationTarget, EzeeError, Modifier,
    ObjectId, Scene, Transform,
};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.,
        })
        .unwrap();
    scene
}

#[test]
fn bevel_modifier_is_non_destructive_and_evaluates_closed_geometry() {
    let mut scene = cube();
    let source_digest = scene.digest().unwrap();
    let result = scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Edge chamfer".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
        panic!()
    };
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.mesh.vertices.len(), 8);
    assert_eq!(object.modifiers.len(), 1);
    assert_eq!(
        object
            .evaluated_mesh()
            .unwrap()
            .validate()
            .unwrap()
            .boundary_edges,
        0
    );
    assert_eq!(object.evaluated_mesh().unwrap().faces.len(), 26);
    assert_ne!(scene.digest().unwrap(), source_digest);
    assert_eq!(object.modifiers[0].id(), modifier_id);
    let info = object.evaluation_info().unwrap();
    assert_eq!(info.source_mesh.vertices, 8);
    assert_eq!(info.evaluated_mesh.vertices, 24);
    assert_eq!(info.modifier_ids, vec![modifier_id]);
    assert!(!info.dependency_key.is_empty());
}

#[test]
fn modifier_mute_visibility_order_and_parameter_validation_are_transactional() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "A".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let id = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
    let source_stats = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluated_mesh()
        .unwrap()
        .validate()
        .unwrap();
    let muted = Modifier::Bevel(BevelModifier {
        boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
        id,
        name: "A".into(),
        width: 0.1,
        segments: 1,
        profile: 0.5,
        miter: ezee_core::MiterMode::Auto,
        clamp_overlap: false,
        profile_curve: None,
        enabled: false,
        show_viewport: true,
        show_render: true,
        edge_mask: vec![],
        vertex_mask: vec![],
    });
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: muted,
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluated_mesh()
            .unwrap()
            .validate()
            .unwrap()
            .vertices,
        8
    );
    let before = scene.clone();
    assert!(scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Bad".into(),
            width: 0.1,
            segments: 17,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before.digest().unwrap());
    let enabled = Modifier::Bevel(BevelModifier {
        boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
        id,
        name: "A".into(),
        width: 0.1,
        segments: 1,
        profile: 0.5,
        miter: ezee_core::MiterMode::Auto,
        clamp_overlap: false,
        profile_curve: None,
        enabled: true,
        show_viewport: false,
        show_render: true,
        edge_mask: vec![],
        vertex_mask: vec![],
    });
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: enabled,
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluated_mesh()
            .unwrap()
            .validate()
            .unwrap()
            .vertices,
        8
    );
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(ezee_core::EvaluationTarget::Render)
            .unwrap()
            .vertices
            .len(),
        24
    );
    assert_eq!(source_stats.vertices, 24); // source_stats records the original enabled evaluation
}

#[test]
fn modifier_reorder_apply_remove_history_and_id_watermarks_work() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "First".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let first = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Second".into(),
            width: 0.01,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let second = scene.object(ObjectId(1)).unwrap().modifiers[1].id();
    let expected = scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap();
    let edited = scene.digest().unwrap();
    // Moving a wide bevel after a tiny one cannot fit: reject atomically.
    assert!(scene
        .execute(Command::MoveModifier {
            object_id: ObjectId(1),
            modifier_id: second,
            index: 0
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), edited);
    scene
        .execute(Command::RemoveModifier {
            object_id: ObjectId(1),
            modifier_id: second,
        })
        .unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 2);
    let applied = scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: second,
            target: ezee_core::EvaluationTarget::Viewport,
        })
        .unwrap();
    let CommandResult::ModifierApplied {
        applied_ids, mesh, ..
    } = &applied.results[0]
    else {
        panic!()
    };
    assert_eq!(*applied_ids, vec![first, second]);
    assert_eq!(mesh.vertices, expected.vertices.len());
    assert!(scene.object(ObjectId(1)).unwrap().modifiers.is_empty());
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, expected);
    scene.undo().unwrap();
    scene.undo().unwrap();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "New".into(),
            width: 0.01,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    assert!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .modifiers
            .last()
            .unwrap()
            .id()
            .0
            > second.0
    );
}

#[test]
fn modifier_failures_use_structured_errors_and_failed_batches_rollback() {
    let mut scene = cube();
    let bad = Command::AddBevel {
        object_id: ObjectId(1),
        name: "bad".into(),
        width: 0.2,
        segments: 1,
        profile: 0.0,
        edge_mask: vec![],
        vertex_mask: vec![],
    };
    assert!(matches!(
        scene.execute(bad),
        Err(EzeeError::InvalidArgument(_))
    ));
    let before = scene.clone();
    let good = Command::AddBevel {
        object_id: ObjectId(1),
        name: "good".into(),
        width: 0.2,
        segments: 1,
        profile: 0.5,
        edge_mask: vec![],
        vertex_mask: vec![],
    };
    let invalid = Command::AddBevel {
        object_id: ObjectId(1),
        name: "invalid".into(),
        width: 0.2,
        segments: 0,
        profile: 0.5,
        edge_mask: vec![],
        vertex_mask: vec![],
    };
    assert!(scene
        .execute_batch(scene.project_id, scene.revision, vec![good, invalid], false)
        .is_err());
    assert_eq!(scene.digest().unwrap(), before.digest().unwrap());
}

#[test]
fn legacy_schemas_migrate_and_modifiers_round_trip() {
    let mut scene = cube();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modifiers.ezee");
    for version in [1, 2] {
        let mut legacy = serde_json::to_value(&scene).unwrap();
        legacy["schema_version"] = version.into();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("modifier_watermarks");
        for object in legacy["contents"]["objects"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            object.as_object_mut().unwrap().remove("modifiers");
            object.as_object_mut().unwrap().remove("next_modifier_id");
        }
        if version == 1 {
            legacy["contents"]["selection"]
                .as_object_mut()
                .unwrap()
                .remove("edges");
        }
        let bytes = serde_json::to_vec(&legacy).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let migrated = Scene::open(&path).unwrap();
        assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
        assert_eq!(migrated.project_id, scene.project_id);
        assert_eq!(migrated.revision, scene.revision);
        assert_eq!(migrated.objects(), scene.objects());
        assert_eq!(migrated.selection(), scene.selection());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Persisted".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    scene.save(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert_eq!(reopened.objects(), scene.objects());
    assert_eq!(
        reopened
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap(),
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap()
    );
}

#[test]
fn render_only_failure_and_source_edit_failure_roll_back_all_state() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Guard".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let Modifier::Bevel(mut render_only) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone()
    else {
        panic!("expected bevel")
    };
    render_only.show_viewport = false;
    render_only.width = 100.;
    assert!(matches!(
        scene.execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Bevel(render_only),
        }),
        Err(EzeeError::ModifierEvaluation { .. })
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    // The source inset is valid alone, but too narrow for the existing bevel.
    assert!(matches!(
        scene.execute(Command::Inset {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            amount: 0.05,
        }),
        Err(EzeeError::ModifierEvaluation { .. })
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}

#[test]
fn geometry_dependency_key_ignores_object_transform_and_tracks_stack_settings() {
    let mut scene = cube();
    let original = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluation_key(EvaluationTarget::Viewport)
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [3., 2., 1.],
                ..Transform::default()
            },
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluation_key(EvaluationTarget::Viewport)
            .unwrap(),
        original
    );
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Keyed".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_ne!(
        object.evaluation_key(EvaluationTarget::Viewport).unwrap(),
        original
    );
    assert_ne!(
        object.evaluation_key(EvaluationTarget::Viewport).unwrap(),
        object.evaluation_key(EvaluationTarget::Render).unwrap()
    );
}

#[test]
fn apply_prefix_preserves_evaluated_result_suffix_and_history() {
    let mut scene = cube();
    for (name, width) in [("First", 0.1), ("Second", 0.01)] {
        scene
            .execute(Command::AddBevel {
                object_id: ObjectId(1),
                name: name.into(),
                width,
                segments: 1,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
    }
    let object = scene.object(ObjectId(1)).unwrap();
    let first = object.modifiers[0].id();
    let second = object.modifiers[1].id();
    let expected = object.evaluated_mesh().unwrap();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    let before = scene.digest().unwrap();
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: first,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.modifiers.len(), 1);
    assert_eq!(object.modifiers[0].id(), second);
    assert_eq!(object.mesh.vertices.len(), 24);
    assert_eq!(object.evaluated_mesh().unwrap(), expected);
    assert!(scene.selection().faces.is_empty());
    let applied = scene.digest().unwrap();
    assert!(matches!(
        scene.execute(Command::RemoveModifier {
            object_id: ObjectId(1),
            modifier_id: first,
        }),
        Err(EzeeError::ModifierNotFound(_))
    ));
    assert_eq!(scene.digest().unwrap(), applied);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap(),
        expected
    );
}

#[test]
fn valid_reorder_and_skipped_prefix_persist_without_changing_source() {
    let mut scene = cube();
    for width in [0.1, 0.01] {
        scene
            .execute(Command::AddBevel {
                object_id: ObjectId(1),
                name: "Reorder".into(),
                width,
                segments: 1,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
    }
    let Modifier::Bevel(mut first) = scene.object(ObjectId(1)).unwrap().modifiers[0].clone() else {
        panic!("expected bevel")
    };
    first.enabled = false;
    let first_id = first.id;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Bevel(first),
        })
        .unwrap();
    scene
        .execute(Command::MoveModifier {
            object_id: ObjectId(1),
            modifier_id: first_id,
            index: 1,
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reordered.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(scene.objects(), reopened.objects());
    assert_eq!(
        reopened.object(ObjectId(1)).unwrap().modifiers[1].id(),
        first_id
    );
    // Apply only a muted prefix: remove it without changing source geometry.
    scene
        .execute(Command::MoveModifier {
            object_id: ObjectId(1),
            modifier_id: first_id,
            index: 0,
        })
        .unwrap();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let evaluated = scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap();
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: first_id,
            target: EvaluationTarget::Render,
        })
        .unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, source);
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 1);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap(),
        evaluated
    );
}
