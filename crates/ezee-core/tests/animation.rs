use ezee_core::{
    AnimationSettings, Command, ComponentId, Interpolation, ObjectId, Scene, ShapeKeyVertex,
    Transform, TransformKeyframe,
};

fn cube_scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Animated".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn transform_keyframes_interpolate_and_round_trip() {
    let mut scene = cube_scene();
    scene
        .execute(Command::SetAnimationSettings {
            settings: AnimationSettings {
                frame_start: 0.0,
                frame_end: 20.0,
                frame_rate: 30.0,
            },
        })
        .unwrap();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame: 0.0,
                transform: Transform::default(),
                interpolation: Interpolation::Linear,
            },
        })
        .unwrap();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame: 10.0,
                transform: Transform {
                    translation: [10.0, 2.0, 0.0],
                    rotation_degrees: [0.0, 90.0, 0.0],
                    scale: [2.0, 2.0, 2.0],
                },
                interpolation: Interpolation::Linear,
            },
        })
        .unwrap();
    let transform = scene
        .object(ObjectId(1))
        .unwrap()
        .transform_at(5.0)
        .unwrap();
    assert_eq!(transform.translation, [5.0, 1.0, 0.0]);
    assert_eq!(transform.rotation_degrees, [0.0, 45.0, 0.0]);
    assert_eq!(transform.scale, [1.5, 1.5, 1.5]);
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .transform_at(10.0)
            .unwrap()
            .translation,
        [10.0, 2.0, 0.0]
    );
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame: 0.0,
                transform: Transform::default(),
                interpolation: Interpolation::Step,
            },
        })
        .unwrap();
    let stepped = scene
        .object(ObjectId(1))
        .unwrap()
        .transform_at(5.0)
        .unwrap();
    assert_eq!(stepped.translation, [0.0, 0.0, 0.0]);
    scene.execute(Command::SetFrame { frame: 5.0 }).unwrap();
    let digest = scene.digest().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("animated.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(reopened.current_frame, 5.0);
    assert_eq!(reopened.animation_settings.frame_rate, 30.0);
    assert_eq!(reopened.digest().unwrap(), digest);
}

#[test]
fn shape_key_weights_deform_basis_before_modifiers() {
    let mut scene = cube_scene();
    let id = match scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Lift".into(),
        })
        .unwrap()
        .results
        .pop()
        .unwrap()
    {
        ezee_core::CommandResult::AnimationChanged {
            shape_key_id: Some(id),
            ..
        } => id,
        other => panic!("unexpected result: {other:?}"),
    };
    let mesh = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let vertex = mesh.vertex(ComponentId(7)).unwrap();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: id,
            vertices: vec![ShapeKeyVertex {
                vertex_id: vertex.id,
                position: [
                    vertex.position[0],
                    vertex.position[1],
                    vertex.position[2] + 2.0,
                ],
            }],
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: id,
            frame: 0.0,
            weight: 0.0,
            interpolation: Interpolation::Linear,
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: id,
            frame: 10.0,
            weight: 1.0,
            interpolation: Interpolation::Linear,
        })
        .unwrap();
    let evaluated = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate_at(ezee_core::EvaluationTarget::Viewport, 5.0)
        .unwrap();
    assert!(
        (evaluated.vertex(vertex.id).unwrap().position[2] - vertex.position[2] - 1.0).abs() < 1e-5
    );
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: id,
            frame: 0.0,
            weight: 0.0,
            interpolation: Interpolation::Step,
        })
        .unwrap();
    let stepped = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate_at(ezee_core::EvaluationTarget::Viewport, 5.0)
        .unwrap();
    assert_eq!(
        stepped.vertex(vertex.id).unwrap().position[2],
        vertex.position[2]
    );
    let error = scene
        .execute(Command::Inset {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(10)],
            amount: 0.1,
        })
        .unwrap_err();
    assert!(error.to_string().contains("shape keys"));
}
