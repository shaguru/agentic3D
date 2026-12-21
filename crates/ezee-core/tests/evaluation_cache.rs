use ezee_core::{Command, EvaluationTarget, MirrorAxis, Modifier, ObjectId, Scene, Transform};
use tempfile::tempdir;

fn scene_with_two_modifiers() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cache cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Array".into(),
            count: 2,
            offset: [2.5, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    scene
        .execute(Command::AddMirror {
            object_id: ObjectId(1),
            name: "Mirror".into(),
            axis: MirrorAxis::X,
            merge: false,
            clipping: false,
            bisect: false,
            merge_distance: 0.001,
        })
        .unwrap();
    scene
}

#[test]
fn repeated_evaluation_reuses_the_exact_branch_without_changing_digest() {
    let scene = scene_with_two_modifiers();
    let object = scene.object(ObjectId(1)).unwrap();
    let digest = scene.digest().unwrap();
    let before = object.evaluation_cache_stats();

    let first = object.evaluate(EvaluationTarget::Viewport).unwrap();
    let after_first = object.evaluation_cache_stats();
    let second = object.evaluate(EvaluationTarget::Viewport).unwrap();
    let after_second = object.evaluation_cache_stats();

    assert_eq!(first, second);
    assert!(
        after_first.entries >= 3,
        "source and both prefixes should cache"
    );
    assert!(after_second.hits > after_first.hits);
    assert_eq!(after_second.entries, after_first.entries);
    assert_eq!(scene.digest().unwrap(), digest);
    assert!(after_first.misses >= before.misses);
}

#[test]
fn editing_a_later_modifier_reuses_earlier_prefix_and_replaces_only_that_branch() {
    let mut scene = scene_with_two_modifiers();
    let object = scene.object(ObjectId(1)).unwrap();
    object.evaluate(EvaluationTarget::Viewport).unwrap();
    let before = object.evaluation_cache_stats();
    let Modifier::Mirror(mut mirror) = object.modifiers[1].clone() else {
        panic!("expected mirror modifier")
    };
    mirror.axis = MirrorAxis::Y;

    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Mirror(mirror),
        })
        .unwrap();

    let object = scene.object(ObjectId(1)).unwrap();
    let after_edit = object.evaluation_cache_stats();
    assert!(after_edit.prefix_hits > before.prefix_hits);
    assert!(after_edit.misses > before.misses);
    assert_eq!(after_edit.entries, before.entries);
    object.evaluate(EvaluationTarget::Viewport).unwrap();
    let after_repeat = object.evaluation_cache_stats();
    assert!(after_repeat.hits > after_edit.hits);
    assert_eq!(after_repeat.entries, after_edit.entries);
}

#[test]
fn render_and_viewport_cache_branches_are_independent() {
    let scene = scene_with_two_modifiers();
    let object = scene.object(ObjectId(1)).unwrap();
    object.evaluate(EvaluationTarget::Viewport).unwrap();
    object.evaluate(EvaluationTarget::Render).unwrap();
    let stats = object.evaluation_cache_stats();
    assert!(stats.entries >= 6);
}

#[test]
fn editing_the_source_mesh_invalidates_every_modifier_prefix() {
    let mut scene = scene_with_two_modifiers();
    scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap();
    let before = scene.object(ObjectId(1)).unwrap().evaluation_cache_stats();

    scene
        .execute(Command::Inset {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(10)],
            amount: 0.1,
        })
        .unwrap();
    scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap();
    let after = scene.object(ObjectId(1)).unwrap().evaluation_cache_stats();

    assert!(after.misses > before.misses);
    assert_eq!(after.prefix_hits, before.prefix_hits);
}

#[test]
fn cache_entries_are_bounded_across_many_animation_frames() {
    let scene = scene_with_two_modifiers();
    let object = scene.object(ObjectId(1)).unwrap();
    for frame in 0..100 {
        object
            .evaluate_at(EvaluationTarget::Viewport, frame as f32)
            .unwrap();
    }
    assert!(object.evaluation_cache_stats().entries <= 64);
}

#[test]
fn cache_state_is_not_persisted_in_native_projects() {
    let mut scene = scene_with_two_modifiers();
    scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap();
    let digest = scene.digest().unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("cache.ezee");
    scene.save_as(&path).unwrap();

    let serialized = std::fs::read_to_string(&path).unwrap();
    assert!(!serialized.contains("evaluation_cache"));
    let reopened = Scene::open(path).unwrap();
    assert_eq!(reopened.digest().unwrap(), digest);
}

#[test]
fn digest_cache_tracks_public_scene_settings_mutations() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Digest cache cube".into(),
            size: 2.0,
        })
        .unwrap();
    let original = scene.digest().unwrap();
    scene.render_settings.environment[0] += 0.125;
    let changed_lighting = scene.digest().unwrap();
    assert_ne!(changed_lighting, original);
    scene.current_frame = 1.0;
    let changed_frame = scene.digest().unwrap();
    assert_ne!(changed_frame, changed_lighting);
}
