use ezee_core::{
    AnimationAction, AnimationClip, AnimationShapeKeyTrack, AnimationTransformTrack, Command,
    EvaluationTarget, Interpolation, ObjectId, Scene, Transform, TransformKeyframe,
};

fn scene_with_cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Clip cube".into(),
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
                    frame: 20.0,
                    transform: Transform {
                        translation: [10.0, 0.0, 0.0],
                        ..Transform::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            ],
        }],
        shape_key_tracks: Vec::new(),
    }
}

#[test]
fn named_action_and_clip_sample_deterministically() {
    let mut scene = scene_with_cube();
    scene.add_animation_action(action()).unwrap();
    scene
        .add_animation_clip(AnimationClip {
            name: "Bounce strip".into(),
            action: "Bounce".into(),
            frame_start: 100.0,
            frame_end: 120.0,
            action_frame_start: 0.0,
            action_frame_end: 20.0,
            looped: false,
        })
        .unwrap();

    let sampled = scene
        .transform_in_action_at(ObjectId(1), "Bounce", 10.0)
        .unwrap();
    assert_eq!(sampled.translation, [5.0, 0.0, 0.0]);
    let clipped = scene
        .transform_in_clip_at(ObjectId(1), "Bounce strip", 110.0)
        .unwrap();
    assert_eq!(clipped.translation, [5.0, 0.0, 0.0]);
    let mesh = scene
        .evaluate_object_in_clip_at(
            ObjectId(1),
            "Bounce strip",
            EvaluationTarget::Viewport,
            110.0,
        )
        .unwrap();
    assert_eq!(mesh.vertices.len(), 8);
}

#[test]
fn looping_clip_wraps_and_action_duplication_is_independent() {
    let mut scene = scene_with_cube();
    scene.add_animation_action(action()).unwrap();
    scene
        .duplicate_animation_action("Bounce", "Bounce copy".into())
        .unwrap();
    scene
        .add_animation_clip(AnimationClip {
            name: "Loop".into(),
            action: "Bounce copy".into(),
            frame_start: 0.0,
            frame_end: 10.0,
            action_frame_start: 0.0,
            action_frame_end: 20.0,
            looped: true,
        })
        .unwrap();

    assert_eq!(scene.animation_actions().len(), 2);
    assert_eq!(scene.animation_clips().len(), 1);
    assert_eq!(
        scene
            .animation_clip("Loop")
            .unwrap()
            .map_frame(15.0)
            .unwrap(),
        10.0
    );
    assert!(scene.animation_action("Missing").is_err());
}

#[test]
fn actions_and_clips_survive_save_reopen_with_same_digest() {
    let mut scene = scene_with_cube();
    scene.add_animation_action(action()).unwrap();
    scene
        .add_animation_clip(AnimationClip {
            name: "Saved strip".into(),
            action: "Bounce".into(),
            frame_start: 0.0,
            frame_end: 20.0,
            action_frame_start: 0.0,
            action_frame_end: 20.0,
            looped: false,
        })
        .unwrap();
    let digest = scene.digest().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("clips.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.digest().unwrap(), digest);
    assert_eq!(reopened.animation_actions(), scene.animation_actions());
    assert_eq!(reopened.animation_clips(), scene.animation_clips());
}

#[test]
fn invalid_action_and_clip_references_are_rejected() {
    let mut scene = scene_with_cube();
    let mut invalid = action();
    invalid.transform_tracks[0].keyframes.reverse();
    assert!(scene.add_animation_action(invalid).is_err());
    assert!(scene
        .add_animation_clip(AnimationClip {
            name: "No action".into(),
            action: "Missing".into(),
            frame_start: 0.0,
            frame_end: 10.0,
            action_frame_start: 0.0,
            action_frame_end: 10.0,
            looped: false,
        })
        .is_err());
}

#[allow(dead_code)]
fn _shape_track_type_remains_public() {
    let _ = AnimationShapeKeyTrack {
        object_id: ObjectId(1),
        shape_key_id: ezee_core::ShapeKeyId(1),
        keyframes: Vec::new(),
    };
}
