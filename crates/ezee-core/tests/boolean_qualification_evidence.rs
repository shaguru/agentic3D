use ezee_core::{
    general_boolean_ledger, general_boolean_mesh_apply_plan, general_boolean_output_audit,
    general_boolean_result, general_boolean_source_audit, GeneralBooleanLimits,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand, GeneralBooleanOutputLimits,
    GeneralBooleanQualificationEvidence, GeneralBooleanQualificationEvidenceMatrix,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, GeneralBooleanSourceAuditLimits,
    GeneralBooleanSourceAuditPolicy, Mesh,
};

fn tetrahedron(name: &str, side: f32, offset: [f32; 3]) -> Mesh {
    let [x, y, z] = offset;
    serde_json::from_value(serde_json::json!({
        "name": name,
        "vertices": [
            {"id": 1, "position": [x, y, z]},
            {"id": 2, "position": [x + side, y, z]},
            {"id": 3, "position": [x, y + side, z]},
            {"id": 4, "position": [x, y, z + side]},
        ],
        "faces": [
            {"id": 5, "vertices": [1, 3, 2]},
            {"id": 6, "vertices": [1, 2, 4]},
            {"id": 7, "vertices": [1, 4, 3]},
            {"id": 8, "vertices": [2, 3, 4]},
        ],
        "next_component_id": 9,
    }))
    .unwrap()
}

fn evidence() -> (
    Mesh,
    Mesh,
    ezee_core::GeneralBooleanLedger,
    ezee_core::GeneralBooleanSelfIntersectionAudit,
    ezee_core::GeneralBooleanSelfIntersectionAudit,
    ezee_core::GeneralBooleanResult,
    ezee_core::GeneralBooleanOutputAudit,
    ezee_core::GeneralBooleanMeshApplyPlan,
) {
    let left = tetrahedron("qualification-evidence-left", 2.0, [0.0; 3]);
    let right = tetrahedron("qualification-evidence-right", 2.0, [0.35; 3]);
    let ledger = general_boolean_ledger(&left, &right, GeneralBooleanLimits::default()).unwrap();
    let left_audit = general_boolean_source_audit(
        &left,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap();
    let right_audit = general_boolean_source_audit(
        &right,
        GeneralBooleanOperand::Right,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .unwrap();
    let operation = GeneralBooleanResultOperation::Difference;
    let result = general_boolean_result(
        &left,
        &right,
        operation,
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
    let apply = general_boolean_mesh_apply_plan(
        &left,
        &right,
        operation,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap();
    (
        left,
        right,
        ledger,
        left_audit,
        right_audit,
        result,
        output,
        apply,
    )
}

#[test]
fn matrix_is_stable_and_explains_open_gates() {
    let (left, right, ledger, left_audit, right_audit, result, output, apply) = evidence();
    let input = || GeneralBooleanQualificationEvidence {
        left: &left,
        right: &right,
        ledger: &ledger,
        left_source_audit: &left_audit,
        right_source_audit: &right_audit,
        result: &result,
        output_audit: &output,
        apply_plan: &apply,
    };
    let first = GeneralBooleanQualificationEvidenceMatrix::from_evidence(input()).unwrap();
    let second = GeneralBooleanQualificationEvidenceMatrix::from_evidence(input()).unwrap();
    assert_eq!(first, second);
    assert!(first.all_complete);
    assert!(!first.all_qualified);
    assert!(first.predicate.qualified);
    assert!(first.contact.qualified);
    assert!(first.construction.complete);
    assert!(!first.construction.qualified);
    assert!(first
        .construction
        .failures
        .iter()
        .any(|reason| reason.contains("propagated construction")));
    assert!(first.output.complete);
    assert!(!first.output.qualified);
    assert!(!first.publication_ready);
    assert!(!first.mutation_ready);
    assert!(!first.digest.is_empty());
}

#[test]
fn matrix_refuses_non_finite_result_evidence() {
    let (left, right, ledger, left_audit, right_audit, mut result, output, apply) = evidence();
    result.vertices[0].point[0] = f64::NAN;
    let error = GeneralBooleanQualificationEvidenceMatrix::from_evidence(
        GeneralBooleanQualificationEvidence {
            left: &left,
            right: &right,
            ledger: &ledger,
            left_source_audit: &left_audit,
            right_source_audit: &right_audit,
            result: &result,
            output_audit: &output,
            apply_plan: &apply,
        },
    )
    .expect_err("non-finite result evidence must be rejected");
    assert!(error.to_string().contains("non-finite"));
}
