use ezee_core::{
    Command, EvaluationTarget, GeneralBooleanQualificationDomainEvidence,
    GeneralBooleanQualificationEvidenceDomain, GeneralBooleanQualificationEvidenceMatrix,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanSceneApplyPreviewRequest, GeneralBooleanSceneQualificationBridge, Scene,
};

fn scene_with_two_cubes() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "bridge target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "bridge operand".into(),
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
        candidate_digest: "bridge-candidate".into(),
        output_audit_digest: "bridge-output".into(),
    }
}

fn domain(
    domain: GeneralBooleanQualificationEvidenceDomain,
) -> GeneralBooleanQualificationDomainEvidence {
    GeneralBooleanQualificationDomainEvidence {
        domain,
        complete: false,
        qualified: false,
        checks: 1,
        failures: vec!["gate remains open".into()],
    }
}

fn matrix() -> GeneralBooleanQualificationEvidenceMatrix {
    GeneralBooleanQualificationEvidenceMatrix {
        version: 1,
        predicate: domain(GeneralBooleanQualificationEvidenceDomain::Predicate),
        construction: domain(GeneralBooleanQualificationEvidenceDomain::Construction),
        contact: domain(GeneralBooleanQualificationEvidenceDomain::Contact),
        output: domain(GeneralBooleanQualificationEvidenceDomain::Output),
        all_complete: false,
        all_qualified: false,
        publication_ready: false,
        mutation_ready: false,
        digest: "bridge-evidence".into(),
    }
}

#[test]
fn bridge_is_stable_diagnostic_and_refuses_open_gates() {
    let scene = scene_with_two_cubes();
    let preview = scene
        .general_boolean_scene_apply_preview(request())
        .unwrap();
    let evidence = matrix();
    let first =
        GeneralBooleanSceneQualificationBridge::from_matrix_and_preview(&evidence, &preview)
            .unwrap();
    let second =
        GeneralBooleanSceneQualificationBridge::from_matrix_and_preview(&evidence, &preview)
            .unwrap();
    assert_eq!(first, second);
    assert!(first.diagnostic_only);
    assert!(!first.can_apply);
    assert!(!first.evidence_complete);
    assert!(!first.evidence_qualified);
    assert!(first
        .unavailable_gates
        .contains(&"qualification_evidence_incomplete".to_owned()));
    assert!(first
        .require_ready()
        .unwrap_err()
        .to_string()
        .contains("Apply remains unavailable"));
    first.revalidate(&scene, &evidence).unwrap();
}

#[test]
fn bridge_refuses_evidence_or_scene_guard_drift() {
    let mut scene = scene_with_two_cubes();
    let evidence = matrix();
    let preview = scene
        .general_boolean_scene_apply_preview(request())
        .unwrap();
    let bridge =
        GeneralBooleanSceneQualificationBridge::from_matrix_and_preview(&evidence, &preview)
            .unwrap();

    let mut changed_evidence = evidence.clone();
    changed_evidence.digest = "different-evidence".into();
    let evidence_error = bridge.revalidate(&scene, &changed_evidence).unwrap_err();
    assert!(evidence_error
        .to_string()
        .contains("evidence digest changed"));

    scene
        .execute(Command::AddArray {
            object_id: ezee_core::ObjectId(2),
            name: "bridge drift".into(),
            count: 1,
            offset: [0.0, 0.0, 0.0],
            object_offset: Default::default(),
        })
        .unwrap();
    let scene_error = bridge.revalidate(&scene, &evidence).unwrap_err();
    assert!(scene_error
        .to_string()
        .contains("scene Apply guard changed"));
}
