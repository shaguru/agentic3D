use ezee_core::{
    Command, CommandResult, ComponentId as Id, ComponentTargets, EvaluationTarget, Modifier,
    ObjectId, Scene, Transform, TransformSpace,
};
use glam::Vec3;

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Transform fixture".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn edit(transform: Transform, space: TransformSpace) -> Command {
    Command::TransformComponents {
        object_id: ObjectId(1),
        targets: ComponentTargets {
            faces: vec![Id(10)],
            ..Default::default()
        },
        transform,
        space,
        pivot: None,
    }
}

#[test]
fn world_offsets_use_the_animated_rotated_scaled_object_matrix() {
    let mut scene = cube();
    let pose = Transform {
        translation: [7., -3., 2.],
        rotation_degrees: [0., 0., 90.],
        scale: [2., 3., 4.],
    };
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: ezee_core::TransformKeyframe {
                frame: 10.,
                transform: pose.clone(),
                interpolation: ezee_core::Interpolation::Linear,
            },
        })
        .unwrap();
    scene.execute(Command::SetFrame { frame: 10. }).unwrap();
    let before = scene.object(ObjectId(1)).unwrap().clone();
    let delta = Vec3::new(0.6, 0.2, 0.8);
    scene
        .execute(edit(
            Transform {
                translation: delta.to_array(),
                ..Default::default()
            },
            TransformSpace::World,
        ))
        .unwrap();
    let after = scene.object(ObjectId(1)).unwrap();
    assert_eq!(after.transform, before.transform);
    assert_eq!(after.transform_keyframes, before.transform_keyframes);
    for id in [Id(5), Id(6), Id(7), Id(8)] {
        let a = pose
            .matrix()
            .transform_point3(Vec3::from(before.mesh.vertex(id).unwrap().position));
        let b = pose
            .matrix()
            .transform_point3(Vec3::from(after.mesh.vertex(id).unwrap().position));
        assert!((b - a - delta).length() < 1e-5, "{a:?} {b:?}");
    }
    assert_eq!(
        after.mesh.vertex(Id(1)).unwrap(),
        before.mesh.vertex(Id(1)).unwrap()
    );
}

#[test]
fn centroid_pivot_and_explicit_pivot_apply_scale_then_xyz_rotation_then_offset() {
    let mut scene = cube();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let transform = Transform {
        translation: [0.0, 0.0, 0.2],
        rotation_degrees: [0., 0., 15.],
        scale: [0.8, 0.8, 1.],
    };
    let result = scene
        .execute(edit(transform.clone(), TransformSpace::Local))
        .unwrap();
    let CommandResult::GeometryChanged {
        pivot, vertex_ids, ..
    } = &result.results[0]
    else {
        panic!()
    };
    assert_eq!(*pivot, [0., 0., 1.]);
    for id in vertex_ids {
        let before = Vec3::from(source.vertex(*id).unwrap().position);
        let expected = transform.matrix().transform_point3(before - Vec3::Z) + Vec3::Z;
        assert!(
            (Vec3::from(
                scene
                    .object(ObjectId(1))
                    .unwrap()
                    .mesh
                    .vertex(*id)
                    .unwrap()
                    .position
            ) - expected)
                .length()
                < 1e-5
        );
    }
    scene.undo().unwrap();
    let mut command = edit(transform.clone(), TransformSpace::Local);
    if let Command::TransformComponents { pivot, .. } = &mut command {
        *pivot = Some([0.; 3]);
    }
    scene.execute(command).unwrap();
    let point = Vec3::from(source.vertex(Id(5)).unwrap().position);
    let expected = transform.matrix().transform_point3(point);
    assert!(
        (Vec3::from(
            scene
                .object(ObjectId(1))
                .unwrap()
                .mesh
                .vertex(Id(5))
                .unwrap()
                .position
        ) - expected)
            .length()
            < 1e-5
    );
}

#[test]
fn dry_run_preview_and_commit_agree_and_journal_replays_after_save() {
    let mut scene = cube();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let log = scene.command_log_file().unwrap();
    let command = edit(
        Transform {
            translation: [0., 0., 0.3],
            ..Default::default()
        },
        TransformSpace::Local,
    );
    let preview = scene.preview_commands(vec![command.clone()]).unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        serde_json::to_value(log).unwrap()
    );
    let committed = scene.execute(command.clone()).unwrap();
    assert_eq!(preview.digest().unwrap(), committed.digest);
    assert_eq!(
        serde_json::to_value(dry.results).unwrap(),
        serde_json::to_value(committed.results).unwrap()
    );
    assert_eq!(scene.selection().faces, vec![Id(10)]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("components.ezee");
    scene.save(&path).unwrap();
    assert_eq!(
        Scene::open(&path).unwrap().digest().unwrap(),
        scene.digest().unwrap()
    );
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .summary()
            .unwrap(),
        scene.summary().unwrap()
    );
    let snapshot = scene.summary().unwrap();
    assert!(scene
        .execute_batch(scene.project_id, 0, vec![command], false)
        .is_err());
    assert_eq!(scene.summary().unwrap(), snapshot);
}

#[test]
fn invalid_geometry_numeric_values_and_stale_targets_leave_everything_unchanged() {
    let mut scene = cube();
    let before = serde_json::to_value(&scene).unwrap();
    let log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let mut commands = vec![
        edit(
            Transform {
                translation: [0., 0., -2.],
                ..Default::default()
            },
            TransformSpace::Local,
        ),
        edit(
            Transform {
                scale: [0., 1., 1.],
                ..Default::default()
            },
            TransformSpace::Local,
        ),
        edit(
            Transform {
                translation: [f32::INFINITY, 0., 0.],
                ..Default::default()
            },
            TransformSpace::World,
        ),
    ];
    for targets in [
        ComponentTargets {
            vertices: vec![Id(999)],
            ..Default::default()
        },
        ComponentTargets {
            faces: vec![Id(999)],
            ..Default::default()
        },
        ComponentTargets {
            edges: vec![ezee_core::EdgeRef {
                from: Id(1),
                to: Id(7),
            }],
            ..Default::default()
        },
    ] {
        commands.push(Command::TransformComponents {
            object_id: ObjectId(1),
            targets,
            transform: Transform::default(),
            space: TransformSpace::Local,
            pivot: None,
        });
    }
    let mut bad_pivot = edit(Transform::default(), TransformSpace::Local);
    if let Command::TransformComponents { pivot, .. } = &mut bad_pivot {
        *pivot = Some([f32::NAN, 0., 0.]);
    }
    commands.push(bad_pivot);
    for command in commands {
        assert!(scene.execute(command).is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            log
        );
    }
}

#[test]
fn render_only_modifier_failures_reject_component_edits_and_keep_normals() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Bevel".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
    if let Modifier::Bevel(bevel) = &mut modifier {
        bevel.show_viewport = false;
    }
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let error = scene
        .execute(edit(
            Transform {
                translation: [0., 0., -1.9],
                ..Default::default()
            },
            TransformSpace::Local,
        ))
        .unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(scene.summary().unwrap(), before);
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .is_ok());
}
