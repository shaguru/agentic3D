//! Scene-bound audit for the diagnostic propagation envelope.
//!
//! The envelope remains a pure geometry witness. This test binds its stable
//! digest to the existing Scene Apply qualification bridge so a future agent
//! cannot accidentally treat a stale envelope as an Apply authorization.

use ezee_core::{
    general_boolean_output_audit, general_boolean_propagation_envelope, general_boolean_result,
    Command, EvaluationTarget, GeneralBooleanOutputLimits,
    GeneralBooleanQualificationDomainEvidence, GeneralBooleanQualificationEvidenceDomain,
    GeneralBooleanQualificationEvidenceMatrix, GeneralBooleanResultLimits,
    GeneralBooleanResultOperation, GeneralBooleanSceneApplyPreviewRequest,
    GeneralBooleanSceneQualificationBridge, Mesh, Scene,
};
use serde_json::json;

fn tetrahedron(side: f32, offset: f32) -> Mesh {
    let points = [
        [offset, offset, offset],
        [offset + side, offset, offset],
        [offset, offset + side, offset],
        [offset, offset, offset + side],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": "scene propagation tetrahedron",
        "vertices": points.iter().enumerate().map(|(index, point)| json!({
            "id": index + 1,
            "position": point,
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, vertices)| json!({
            "id": index + 5,
            "vertices": vertices,
        })).collect::<Vec<_>>(),
        "next_component_id": 9,
    }))
    .unwrap()
}

fn envelope() -> ezee_core::GeneralBooleanPropagationEnvelope {
    let left = tetrahedron(2.0, 0.0);
    let right = tetrahedron(2.0, 0.25);
    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap();
    let output = general_boolean_output_audit(
        &left,
        &right,
        &result,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();
    general_boolean_propagation_envelope(&result, &output, [0.0, result.propagated_error_bound])
        .unwrap()
}

fn scene() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "envelope target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "envelope operand".into(),
            size: 1.0,
        })
        .unwrap();
    scene
}

fn matrix(digest: String) -> GeneralBooleanQualificationEvidenceMatrix {
    let domain = |domain| GeneralBooleanQualificationDomainEvidence {
        domain,
        complete: false,
        qualified: false,
        checks: 1,
        failures: vec!["propagation proof remains open".into()],
    };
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
        digest,
    }
}

fn request(digest: &str) -> GeneralBooleanSceneApplyPreviewRequest {
    GeneralBooleanSceneApplyPreviewRequest {
        target_object_id: ezee_core::ObjectId(1),
        operand_object_id: ezee_core::ObjectId(2),
        operation: GeneralBooleanResultOperation::Difference,
        limits: GeneralBooleanResultLimits::default(),
        target: EvaluationTarget::Viewport,
        frame: 0.0,
        candidate_digest: digest.into(),
        output_audit_digest: digest.into(),
    }
}

#[test]
fn envelope_digest_is_bound_to_scene_preview_and_remains_nonmutating() {
    let envelope = envelope();
    let evidence = matrix(envelope.digest.clone());
    let scene = scene();
    let preview = scene
        .general_boolean_scene_apply_preview(request(&envelope.digest))
        .unwrap();
    let bridge =
        GeneralBooleanSceneQualificationBridge::from_matrix_and_preview(&evidence, &preview)
            .unwrap();

    assert_eq!(bridge.matrix_digest, envelope.digest);
    assert_eq!(bridge.request.candidate_digest, envelope.digest);
    assert_eq!(bridge.request.output_audit_digest, envelope.digest);
    assert!(bridge
        .unavailable_gates
        .windows(2)
        .all(|pair| pair[0] <= pair[1]));
    assert!(bridge.diagnostic_only);
    assert!(!bridge.can_apply);
    assert!(!envelope.certified);
    assert!(!envelope.publication_ready);
    assert!(!envelope.mutation_ready);
    assert!(bridge.require_ready().is_err());
    bridge.revalidate(&scene, &evidence).unwrap();
}

#[test]
fn envelope_or_scene_guard_drift_refuses_revalidation() {
    let envelope = envelope();
    let evidence = matrix(envelope.digest.clone());
    let mut scene = scene();
    let preview = scene
        .general_boolean_scene_apply_preview(request(&envelope.digest))
        .unwrap();
    let bridge =
        GeneralBooleanSceneQualificationBridge::from_matrix_and_preview(&evidence, &preview)
            .unwrap();

    let mut changed_evidence = evidence.clone();
    changed_evidence.digest = "stale-envelope".into();
    assert!(bridge
        .revalidate(&scene, &changed_evidence)
        .unwrap_err()
        .to_string()
        .contains("evidence digest changed"));

    scene
        .execute(Command::AddArray {
            object_id: ezee_core::ObjectId(2),
            name: "guard drift".into(),
            count: 1,
            offset: [0.0, 0.0, 0.0],
            object_offset: Default::default(),
        })
        .unwrap();
    assert!(bridge
        .revalidate(&scene, &evidence)
        .unwrap_err()
        .to_string()
        .contains("scene Apply guard changed"));
}
