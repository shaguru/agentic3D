use ezee_core::{
    Command, CommandLogFile, ComponentId as Id, ComponentTargets, EdgeRef, Interpolation, ObjectId,
    Scene, ShapeKeyId, ShapeKeyVertex, Transform, TransformKeyframe, TransformSpace,
};

fn fixture() -> (Scene, ShapeKeyId) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Shape authoring".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Sparse lift".into(),
        })
        .unwrap();
    let shape = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: shape,
            vertices: vec![ShapeKeyVertex {
                vertex_id: Id(7),
                position: [1.0, 1.0, 1.5],
            }],
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: shape,
            frame: 0.0,
            weight: 0.0,
            interpolation: Interpolation::Step,
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: shape,
            frame: 20.0,
            weight: 1.0,
            interpolation: Interpolation::Linear,
        })
        .unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Other target".into(),
        })
        .unwrap();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "Top face".into(),
        })
        .unwrap();
    (scene, shape)
}

fn command(
    shape: ShapeKeyId,
    targets: ComponentTargets,
    transform: Transform,
    space: TransformSpace,
    pivot: Option<[f32; 3]>,
) -> Command {
    Command::TransformShapeKey {
        object_id: ObjectId(1),
        shape_key_id: shape,
        targets,
        transform,
        space,
        pivot,
    }
}

#[test]
fn isolated_cage_uses_full_target_and_sparse_basis_without_touching_document() {
    let (scene, shape) = fixture();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let proxy = scene.shape_key_cage_preview(ObjectId(1), shape).unwrap();
    let target = proxy.object(ObjectId(1)).unwrap();
    assert!(target.shape_keys.is_empty());
    assert_eq!(target.mesh.vertex(Id(7)).unwrap().position, [1.0, 1.0, 1.5]);
    assert_eq!(
        target.mesh.vertex(Id(6)).unwrap().position,
        scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .vertex(Id(6))
            .unwrap()
            .position
    );
    assert_eq!(
        target.mesh.faces,
        scene.object(ObjectId(1)).unwrap().mesh.faces
    );
    assert_eq!(target.mesh.uv0, scene.object(ObjectId(1)).unwrap().mesh.uv0);
    assert_eq!(proxy.revision, scene.revision);
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
}

#[test]
fn shape_transform_preserves_basis_other_targets_weights_uvs_and_selection_sets() {
    let (mut scene, shape) = fixture();
    let basis = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let other = scene.object(ObjectId(1)).unwrap().shape_keys[1].clone();
    let keys = scene.object(ObjectId(1)).unwrap().shape_keys[0]
        .keyframes
        .clone();
    let sets = scene.selection_sets().clone();
    let selection = scene.selection().clone();
    let revision = scene.revision;
    let c = command(
        shape,
        ComponentTargets {
            vertices: vec![Id(7)],
            ..Default::default()
        },
        Transform {
            translation: [0.0, 0.0, 0.25],
            ..Default::default()
        },
        TransformSpace::Local,
        None,
    );
    let predicted = scene
        .execute_batch(scene.project_id, scene.revision, vec![c.clone()], true)
        .unwrap();
    assert_eq!(scene.revision, revision);
    assert_eq!(predicted.digest, scene.digest().unwrap());
    let predicted_scene = scene.preview_commands(vec![c.clone()]).unwrap();
    let result = scene.execute(c).unwrap();
    assert_eq!(result.changed_ids, vec![ObjectId(1)]);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().shape_keys,
        predicted_scene.object(ObjectId(1)).unwrap().shape_keys
    );
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.mesh, basis);
    assert_eq!(object.shape_keys[1], other);
    assert_eq!(object.shape_keys[0].keyframes, keys);
    assert_eq!(
        object.shape_keys[0]
            .vertices
            .iter()
            .find(|v| v.vertex_id == Id(7))
            .unwrap()
            .position,
        [1.0, 1.0, 1.75]
    );
    assert_eq!(scene.selection_sets(), &sets);
    assert_eq!(scene.selection(), &selection);
    assert_eq!(scene.revision, revision + 1);
}

#[test]
fn native_cage_preview_matches_shape_command_for_all_component_modes_and_spaces() {
    let (mut scene, shape) = fixture();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame: 12.0,
                transform: Transform {
                    translation: [1.0, 2.0, 3.0],
                    rotation_degrees: [0.0, 0.0, 30.0],
                    scale: [2.0, 1.0, 0.5],
                },
                interpolation: Interpolation::Linear,
            },
        })
        .unwrap();
    scene.execute(Command::SetFrame { frame: 12.0 }).unwrap();
    let transform = Transform {
        translation: [0.1, 0.0, 0.2],
        rotation_degrees: [5.0, 3.0, 8.0],
        scale: [1.05, 0.95, 1.1],
    };
    for targets in [
        ComponentTargets {
            vertices: vec![Id(7)],
            ..Default::default()
        },
        ComponentTargets {
            edges: vec![EdgeRef::new(Id(6), Id(7)).unwrap()],
            ..Default::default()
        },
        ComponentTargets {
            faces: vec![Id(10)],
            ..Default::default()
        },
    ] {
        for space in [TransformSpace::Local, TransformSpace::World] {
            for pivot in [None, Some([0.2, 0.1, 0.3])] {
                let cage = scene.shape_key_cage_preview(ObjectId(1), shape).unwrap();
                let preview = cage
                    .preview_commands(vec![Command::TransformComponents {
                        object_id: ObjectId(1),
                        targets: targets.clone(),
                        transform: transform.clone(),
                        space,
                        pivot,
                    }])
                    .unwrap();
                let actual = scene
                    .preview_commands(vec![command(
                        shape,
                        targets.clone(),
                        transform.clone(),
                        space,
                        pivot,
                    )])
                    .unwrap();
                let committed = actual.shape_key_cage_preview(ObjectId(1), shape).unwrap();
                assert_eq!(
                    preview.object(ObjectId(1)).unwrap().mesh,
                    committed.object(ObjectId(1)).unwrap().mesh
                );
            }
        }
    }
}

#[test]
fn invalid_target_edits_are_atomic_and_keep_journal_and_redo() {
    let (mut scene, shape) = fixture();
    scene
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Undo me".into(),
        })
        .unwrap();
    scene.undo().unwrap();
    let targets = ComponentTargets {
        vertices: vec![Id(7)],
        ..Default::default()
    };
    let mut cases = vec![
        command(
            ShapeKeyId(999),
            targets.clone(),
            Transform::default(),
            TransformSpace::Local,
            None,
        ),
        command(
            shape,
            ComponentTargets::default(),
            Transform::default(),
            TransformSpace::Local,
            None,
        ),
        command(
            shape,
            ComponentTargets {
                vertices: vec![Id(7), Id(7)],
                ..Default::default()
            },
            Transform::default(),
            TransformSpace::Local,
            None,
        ),
        command(
            shape,
            targets.clone(),
            Transform {
                scale: [0.0, 1.0, 1.0],
                ..Default::default()
            },
            TransformSpace::Local,
            None,
        ),
        command(
            shape,
            targets.clone(),
            Transform::default(),
            TransformSpace::World,
            Some([f32::NAN, 0.0, 0.0]),
        ),
    ];
    cases.push(command(
        shape,
        ComponentTargets {
            vertices: vec![Id(999)],
            ..Default::default()
        },
        Transform::default(),
        TransformSpace::Local,
        None,
    ));
    for c in cases {
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        assert!(scene
            .execute_batch(
                scene.project_id,
                scene.revision,
                vec![
                    Command::Rename {
                        object_id: ObjectId(1),
                        name: "Must roll back".into()
                    },
                    c
                ],
                false
            )
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(scene.can_redo());
    }
}

#[test]
fn target_edits_round_trip_undo_and_replay_with_animation() {
    let (mut scene, shape) = fixture();
    let before = scene.digest().unwrap();
    scene
        .execute(command(
            shape,
            ComponentTargets {
                faces: vec![Id(10)],
                ..Default::default()
            },
            Transform {
                translation: [0.0, 0.0, 0.4],
                ..Default::default()
            },
            TransformSpace::Local,
            None,
        ))
        .unwrap();
    let after = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), after);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shape.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    for frame in [0.0, 10.0, 20.0] {
        assert_eq!(
            scene
                .object(ObjectId(1))
                .unwrap()
                .evaluate_at(ezee_core::EvaluationTarget::Viewport, frame)
                .unwrap(),
            reopened
                .object(ObjectId(1))
                .unwrap()
                .evaluate_at(ezee_core::EvaluationTarget::Viewport, frame)
                .unwrap()
        );
    }
    let log: CommandLogFile = scene.command_log_file().unwrap();
    assert_eq!(log.replay().unwrap().digest().unwrap(), after);
}
