use ezee_core::{
    Command, EvaluationTarget, GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanSceneApplyPreviewRequest, Scene,
};

fn scene_with_two_cubes() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "transaction target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "transaction operand".into(),
            size: 1.0,
        })
        .unwrap();
    scene
}

fn request() -> GeneralBooleanSceneApplyPreviewRequest {
    GeneralBooleanSceneApplyPreviewRequest {
        target_object_id: ezee_core::ObjectId(1),
        operand_object_id: ezee_core::ObjectId(2),
        operation: GeneralBooleanResultOperation::Difference,
        limits: GeneralBooleanResultLimits::default(),
        target: EvaluationTarget::Viewport,
        frame: 0.0,
        candidate_digest: "candidate-digest".into(),
        output_audit_digest: "output-audit-digest".into(),
    }
}

#[test]
fn scene_apply_preview_is_stable_diagnostic_and_nonmutating() {
    let scene = scene_with_two_cubes();
    let before = (scene.revision, scene.digest().unwrap());
    let first = scene
        .general_boolean_scene_apply_preview(request())
        .unwrap();
    let second = scene
        .general_boolean_scene_apply_preview(request())
        .unwrap();
    assert_eq!(first, second);
    assert!(first.diagnostic_only);
    assert!(!first.can_apply);
    assert!(!first.plan.gates.all_satisfied());
    let simulation = first.revalidate(&scene).unwrap();
    assert!(!simulation.would_mutate);
    assert_eq!(simulation.expected_revision, scene.revision);
    assert_eq!(scene.revision, before.0);
    assert_eq!(scene.digest().unwrap(), before.1);
    assert_eq!(
        first.scene_guard.state_digest,
        second.scene_guard.state_digest
    );
}

#[test]
fn revision_and_source_drift_refuse_before_simulation() {
    let mut scene = scene_with_two_cubes();
    let preview = scene
        .general_boolean_scene_apply_preview(request())
        .unwrap();
    scene
        .execute(Command::AddArray {
            object_id: ezee_core::ObjectId(2),
            name: "drift".into(),
            count: 1,
            offset: [0.0, 0.0, 0.0],
            object_offset: Default::default(),
        })
        .unwrap();
    let error = preview.revalidate(&scene).unwrap_err().to_string();
    assert!(error.contains("guard changed") || error.contains("revision"));
}

#[test]
fn candidate_identity_and_invalid_digests_are_bound() {
    let scene = scene_with_two_cubes();
    let first = scene
        .general_boolean_scene_apply_preview(request())
        .unwrap();
    let mut changed = request();
    changed.candidate_digest = "other-candidate".into();
    let second = scene.general_boolean_scene_apply_preview(changed).unwrap();
    assert_ne!(first.plan.plan_digest, second.plan.plan_digest);

    let mut invalid = request();
    invalid.output_audit_digest.clear();
    assert!(scene.general_boolean_scene_apply_preview(invalid).is_err());
}
