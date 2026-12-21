use ezee_core::{
    AnimationAction, AnimationClip, AnimationTransformTrack, Command, CommandResult, FaceUv,
    Interpolation, ObjectId, Scene, Transform, TransformKeyframe,
};

fn scene_with_cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Command cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn action() -> AnimationAction {
    AnimationAction {
        name: "Bounce".into(),
        transform_tracks: vec![AnimationTransformTrack {
            object_id: ObjectId(1),
            keyframes: vec![
                TransformKeyframe {
                    frame: 0.0,
                    transform: Transform::default(),
                    interpolation: Interpolation::Linear,
                },
                TransformKeyframe {
                    frame: 10.0,
                    transform: Transform {
                        translation: [2.0, 0.0, 0.0],
                        ..Transform::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            ],
        }],
        shape_key_tracks: Vec::new(),
    }
}

fn cube_uvs(scene: &Scene) -> Vec<FaceUv> {
    scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .faces
        .iter()
        .map(|face| FaceUv {
            face_id: face.id,
            corners: face
                .vertices
                .iter()
                .enumerate()
                .map(|(index, _)| [face.id.0 as f32, index as f32])
                .collect(),
        })
        .collect()
}

#[test]
fn animation_library_commands_are_typed_replayable_and_persistent() {
    let mut scene = scene_with_cube();

    let result = scene
        .execute(Command::AddAnimationAction { action: action() })
        .unwrap();
    assert!(matches!(
        result.results.as_slice(),
        [CommandResult::AnimationLibraryChanged {
            action: Some(name),
            clip: None
        }] if name == "Bounce"
    ));

    scene
        .execute(Command::DuplicateAnimationAction {
            source: "Bounce".into(),
            name: "Bounce Copy".into(),
        })
        .unwrap();
    let assigned = scene
        .execute(Command::AssignAnimationAction {
            object_id: ObjectId(1),
            action: "Bounce Copy".into(),
        })
        .unwrap();
    assert!(matches!(
        assigned.results.as_slice(),
        [CommandResult::AnimationLibraryChanged {
            action: Some(name),
            clip: None
        }] if name == "Bounce Copy"
    ));
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().transform_keyframes,
        action().transform_tracks[0].keyframes
    );
    scene
        .execute(Command::AddAnimationClip {
            clip: AnimationClip {
                name: "Strip".into(),
                action: "Bounce Copy".into(),
                frame_start: 20.0,
                frame_end: 30.0,
                action_frame_start: 0.0,
                action_frame_end: 10.0,
                looped: false,
            },
        })
        .unwrap();

    assert_eq!(scene.animation_actions().len(), 2);
    assert_eq!(scene.animation_clips().len(), 1);
    assert_eq!(
        scene
            .transform_in_clip_at(ObjectId(1), "Strip", 25.0)
            .unwrap()
            .translation,
        [1.0, 0.0, 0.0]
    );

    let digest = scene.digest().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("animation-commands.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.digest().unwrap(), digest);
    assert_eq!(reopened.animation_actions(), scene.animation_actions());
    assert_eq!(reopened.animation_clips(), scene.animation_clips());
}

#[test]
fn named_uv_commands_publish_results_and_are_visible_to_agents() {
    let mut scene = scene_with_cube();
    let faces = cube_uvs(&scene);
    let result = scene
        .execute(Command::NamedUvSet {
            object_id: ObjectId(1),
            name: "lightmap".into(),
            faces: faces.clone(),
        })
        .unwrap();
    assert!(matches!(
        result.results.as_slice(),
        [CommandResult::UvSetChanged {
            object_id: ObjectId(1),
            name,
            removed: false
        }] if name == "lightmap"
    ));
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().mesh.named_uv_set_names(),
        vec!["lightmap"]
    );

    let transformed_face = faces[0].face_id;
    let before_corner = scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .named_uv_set("lightmap")
        .unwrap()
        .faces
        .get(&transformed_face)
        .unwrap()[0];
    let result = scene
        .execute(Command::NamedUvTransform {
            object_id: ObjectId(1),
            name: "lightmap".into(),
            face_ids: vec![transformed_face],
            translation: [0.25, -0.5],
            rotation_degrees: 90.0,
            scale: [1.0, 1.0],
            pivot: [0.0, 0.0],
        })
        .unwrap();
    assert!(matches!(
        result.results.as_slice(),
        [CommandResult::UvSetChanged {
            object_id: ObjectId(1),
            name,
            removed: false
        }] if name == "lightmap"
    ));
    let after_corner = scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .named_uv_set("lightmap")
        .unwrap()
        .faces
        .get(&transformed_face)
        .unwrap()[0];
    assert_ne!(after_corner, before_corner);
    let retired_face = faces[0].face_id;
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![retired_face],
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let set = object.mesh.named_uv_set("lightmap").unwrap();
    assert!(!set.faces.contains_key(&retired_face));
    assert!(set
        .faces
        .keys()
        .all(|id| object.mesh.faces.iter().any(|face| face.id == *id)));

    let summary = scene.summary().unwrap();
    assert_eq!(summary["animation_actions"], serde_json::json!([]));
    assert!(summary["objects"][0]["uv_sets"]["lightmap"].is_object());

    scene
        .execute(Command::NamedUvClear {
            object_id: ObjectId(1),
            name: "lightmap".into(),
        })
        .unwrap();
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .named_uv_set("lightmap")
        .is_none());

    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::NamedUvClear {
            object_id: ObjectId(1),
            name: "missing".into(),
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
}
