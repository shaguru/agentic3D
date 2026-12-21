use ezee_core::{Command, ObjectId, Scene, Transform, TransformKeyframe};
use glam::Vec3;

fn world_positions(scene: &Scene, frame: f32) -> Vec<Vec3> {
    let object = scene.object(ObjectId(1)).unwrap();
    let matrix = object.transform_at(frame).unwrap().matrix();
    object
        .mesh
        .vertices
        .iter()
        .map(|vertex| matrix.transform_point3(Vec3::from(vertex.position)))
        .collect()
}

#[test]
fn set_origin_preserves_base_and_animated_world_geometry() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Origin cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [3.0, -2.0, 1.5],
                rotation_degrees: [17.0, 31.0, -23.0],
                scale: [1.8, 0.7, 1.2],
            },
        })
        .unwrap();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame: 10.0,
                transform: Transform {
                    translation: [-1.0, 4.0, 0.5],
                    rotation_degrees: [-12.0, 8.0, 42.0],
                    scale: [0.8, 1.4, 1.1],
                },
                interpolation: ezee_core::Interpolation::Linear,
            },
        })
        .unwrap();
    let before_base = world_positions(&scene, 0.0);
    let before_key = world_positions(&scene, 10.0);
    let before_local = scene.object(ObjectId(1)).unwrap().mesh.vertices[0].position;
    let digest_before = scene.digest().unwrap();

    scene
        .execute(Command::SetOrigin {
            object_id: ObjectId(1),
            pivot: [0.5, -0.25, 0.75],
        })
        .unwrap();

    let after_base = world_positions(&scene, 0.0);
    let after_key = world_positions(&scene, 10.0);
    for (before, after) in before_base.iter().zip(after_base.iter()) {
        assert!(
            (*before - *after).length() < 1.0e-5,
            "base world point changed: {before:?} != {after:?}"
        );
    }
    for (before, after) in before_key.iter().zip(after_key.iter()) {
        assert!(
            (*before - *after).length() < 1.0e-5,
            "animated world point changed: {before:?} != {after:?}"
        );
    }
    assert_ne!(scene.digest().unwrap(), digest_before);
    let after_local = scene.object(ObjectId(1)).unwrap().mesh.vertices[0].position;
    assert_eq!(
        after_local,
        [
            before_local[0] - 0.5,
            before_local[1] + 0.25,
            before_local[2] - 0.75,
        ]
    );
}

#[test]
fn set_origin_rejects_modifiers_and_invalid_pivots_atomically() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Origin guarded".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Bevel".into(),
            width: 0.1,
            segments: 2,
            profile: 0.5,
            edge_mask: Vec::new(),
            vertex_mask: Vec::new(),
        })
        .unwrap();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::SetOrigin {
            object_id: ObjectId(1),
            pivot: [0.0, 0.0, 0.0],
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    assert!(scene
        .execute(Command::SetOrigin {
            object_id: ObjectId(1),
            pivot: [f32::NAN, 0.0, 0.0],
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
}
