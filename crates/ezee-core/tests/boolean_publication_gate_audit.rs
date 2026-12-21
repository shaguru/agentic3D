//! Exhaustive audit of the current diagnostic-only Boolean boundaries.
//!
//! This target does not certify geometry. It checks that every currently
//! supported result operation keeps at least one qualification boundary open,
//! that a scene preview never advertises Apply, and that all combinations of
//! transaction gate bits still cannot mutate a runtime plan.

use ezee_core::{
    general_boolean_ledger, general_boolean_mesh_apply_plan, general_boolean_output_audit,
    general_boolean_result, general_boolean_source_audit, ApplyQualificationGates,
    ApplyTransactionError, EvaluationTarget, GeneralBooleanLimits,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand, GeneralBooleanOutputLimits,
    GeneralBooleanQualificationEvidence, GeneralBooleanQualificationEvidenceMatrix,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanSceneApplyPreviewRequest, GeneralBooleanSourceAuditLimits,
    GeneralBooleanSourceAuditPolicy, Mesh, Scene,
};

const OPERATIONS: [GeneralBooleanResultOperation; 3] = [
    GeneralBooleanResultOperation::Union,
    GeneralBooleanResultOperation::Intersection,
    GeneralBooleanResultOperation::Difference,
];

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
    .expect("tetrahedron fixture deserializes")
}

fn scene_with_two_cubes() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(ezee_core::Command::CreateCube {
            name: "publication audit target".into(),
            size: 2.0,
        })
        .expect("target cube");
    scene
        .execute(ezee_core::Command::CreateCube {
            name: "publication audit operand".into(),
            size: 1.0,
        })
        .expect("operand cube");
    scene
}

#[test]
fn every_operation_keeps_publication_and_scene_apply_closed() {
    let scene = scene_with_two_cubes();
    for operation in OPERATIONS {
        let left = tetrahedron("publication audit left", 2.0, [0.0; 3]);
        let right = tetrahedron("publication audit right", 2.0, [0.35; 3]);
        let ledger = general_boolean_ledger(&left, &right, GeneralBooleanLimits::default())
            .expect("contact ledger");
        let left_audit = general_boolean_source_audit(
            &left,
            GeneralBooleanOperand::Left,
            GeneralBooleanSourceAuditLimits::default(),
            GeneralBooleanSourceAuditPolicy::ReportFindings,
        )
        .expect("left source audit");
        let right_audit = general_boolean_source_audit(
            &right,
            GeneralBooleanOperand::Right,
            GeneralBooleanSourceAuditLimits::default(),
            GeneralBooleanSourceAuditPolicy::ReportFindings,
        )
        .expect("right source audit");
        let result = general_boolean_result(
            &left,
            &right,
            operation,
            GeneralBooleanResultLimits::default(),
        )
        .expect("result");
        let output = general_boolean_output_audit(
            &left,
            &right,
            &result,
            GeneralBooleanOutputLimits::default(),
        )
        .expect("output audit");
        let apply = general_boolean_mesh_apply_plan(
            &left,
            &right,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .expect("Apply plan");
        let matrix = GeneralBooleanQualificationEvidenceMatrix::from_evidence(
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
        .expect("qualification matrix");

        assert!(matrix.all_complete);
        assert!(!matrix.all_qualified);
        assert!(!matrix.publication_ready);
        assert!(!matrix.mutation_ready);
        assert!([
            matrix.predicate.qualified,
            matrix.construction.qualified,
            matrix.contact.qualified,
            matrix.output.qualified,
        ]
        .iter()
        .any(|qualified| !qualified));

        let preview = scene
            .general_boolean_scene_apply_preview(GeneralBooleanSceneApplyPreviewRequest {
                target_object_id: ezee_core::ObjectId(1),
                operand_object_id: ezee_core::ObjectId(2),
                operation,
                limits: ezee_core::GeneralBooleanResultLimits::default(),
                target: EvaluationTarget::Viewport,
                frame: 0.0,
                candidate_digest: format!("candidate-{operation:?}"),
                output_audit_digest: format!("output-{operation:?}"),
            })
            .expect("scene Apply preview");
        assert!(preview.diagnostic_only);
        assert!(!preview.can_apply);
        assert!(!preview.plan.gates.all_satisfied());
        assert!(
            !preview
                .revalidate(&scene)
                .expect("revalidation")
                .would_mutate
        );
    }
}

#[test]
fn all_transaction_gate_combinations_remain_non_mutating() {
    let scene = scene_with_two_cubes();
    let preview = scene
        .general_boolean_scene_apply_preview(GeneralBooleanSceneApplyPreviewRequest {
            target_object_id: ezee_core::ObjectId(1),
            operand_object_id: ezee_core::ObjectId(2),
            operation: GeneralBooleanResultOperation::Difference,
            limits: ezee_core::GeneralBooleanResultLimits::default(),
            target: EvaluationTarget::Viewport,
            frame: 0.0,
            candidate_digest: "publication-audit-candidate".into(),
            output_audit_digest: "publication-audit-output".into(),
        })
        .expect("scene Apply preview");

    for mask in 0_u8..16 {
        let mut plan = preview.plan.clone();
        plan.gates = ApplyQualificationGates {
            propagated_error_certified: mask & 0b0001 != 0,
            output_geometry_qualified: mask & 0b0010 != 0,
            scene_dependency_qualified: mask & 0b0100 != 0,
            transactional_apply_ready: mask & 0b1000 != 0,
        };
        let mut runtime = preview.runtime.clone();
        let before = runtime.clone();
        let error = plan
            .commit(&mut runtime)
            .expect_err("diagnostic plan must never mutate");
        assert_eq!(runtime, before);
        if mask == 0b1111 {
            assert_eq!(error, ApplyTransactionError::MutationUnavailable);
        } else {
            assert!(matches!(
                error,
                ApplyTransactionError::QualificationGateClosed { .. }
            ));
        }
    }
}
