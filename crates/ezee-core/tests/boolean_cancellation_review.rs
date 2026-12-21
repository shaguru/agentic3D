//! Public cancellation contracts, reviewed separately from private checkpoint hooks.
//!
//! These tests establish entry refusal, unchanged successful bytes, and source
//! immutability. They deliberately make no timing or mid-work latency claim.

use ezee_core::{
    general_boolean_fragment_ledger, general_boolean_fragment_ledger_with_cancellation,
    general_boolean_intersection_ledger, general_boolean_intersection_ledger_with_cancellation,
    general_boolean_ledger, general_boolean_ledger_with_cancellation,
    general_boolean_mesh_candidate, general_boolean_mesh_candidate_with_cancellation,
    general_boolean_output_audit, general_boolean_output_audit_with_cancellation,
    general_boolean_output_budget, general_boolean_output_budget_with_cancellation,
    general_boolean_output_graph_audit, general_boolean_output_graph_audit_with_cancellation,
    general_boolean_result, general_boolean_result_with_cancellation,
    general_boolean_solid_qualification, general_boolean_solid_qualification_with_cancellation,
    general_boolean_source_audit, general_boolean_source_audit_with_cancellation, EzeeError,
    GeneralBooleanEventLimits, GeneralBooleanFragmentLimits, GeneralBooleanLimits,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand, GeneralBooleanOutputLimits,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, GeneralBooleanSolidLimits,
    GeneralBooleanSourceAuditLimits, GeneralBooleanSourceAuditPolicy, Mesh,
};
use serde::Serialize;
use serde_json::json;
use std::fmt::Debug;
use std::sync::atomic::{AtomicBool, Ordering};

fn tetra(offset: f32, material_offset: u32) -> Mesh {
    let positions = [
        [offset; 3],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name": "cancellation review tetrahedron",
        "vertices": positions.iter().enumerate().map(|(i, point)| {
            json!({"id": i + 1, "position": point})
        }).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(i, corners)| {
            json!({"id": i + 5, "vertices": corners.map(|corner| corner + 1),
                "material_slot": i as u32 + material_offset})
        }).collect::<Vec<_>>(),
        "uv0": {}, "corner_normals": {}, "next_component_id": 9,
    }))
    .unwrap();
    for face in &mesh.faces {
        let normal = mesh.normal(face).unwrap().to_array();
        mesh.corner_normals
            .insert(face.id, vec![normal; face.vertices.len()]);
        mesh.uv0.insert(
            face.id,
            face.vertices
                .iter()
                .map(|id| {
                    let point = mesh.vertex(*id).unwrap().position;
                    [point[0], point[1] + 2.0 * point[2]]
                })
                .collect(),
        );
    }
    mesh.validate().unwrap();
    mesh
}

fn bytes<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

fn same_bytes<T: Serialize>(plain: T, cancellable: T) {
    assert_eq!(bytes(&plain), bytes(&cancellable));
}

fn is_cancelled<T: Debug>(result: ezee_core::Result<T>) {
    let error = result.expect_err("a set token must return no successful output");
    assert!(
        matches!(error, EzeeError::InvalidArgument(_)),
        "unexpected cancellation category: {error}"
    );
    assert!(
        error.to_string().contains("cancel"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn pre_cancel_refuses_every_source_and_fragment_entry_without_mutation() {
    let left = tetra(0.0, 0);
    let right = tetra(0.25, 10);
    let before = bytes(&(&left, &right));
    let token = AtomicBool::new(true);
    is_cancelled(general_boolean_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        &token,
    ));
    for operand in [GeneralBooleanOperand::Left, GeneralBooleanOperand::Right] {
        for policy in [
            GeneralBooleanSourceAuditPolicy::ReportFindings,
            GeneralBooleanSourceAuditPolicy::RejectFindings,
        ] {
            is_cancelled(general_boolean_source_audit_with_cancellation(
                &left,
                operand,
                GeneralBooleanSourceAuditLimits::default(),
                policy,
                &token,
            ));
        }
        is_cancelled(general_boolean_solid_qualification_with_cancellation(
            &left,
            operand,
            GeneralBooleanSolidLimits::default(),
            &token,
        ));
    }
    is_cancelled(general_boolean_intersection_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        &token,
    ));
    is_cancelled(general_boolean_fragment_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        GeneralBooleanFragmentLimits::default(),
        &token,
    ));
    assert!(token.load(Ordering::Acquire));
    assert_eq!(bytes(&(&left, &right)), before);
}

#[test]
fn pre_cancel_refuses_every_result_and_output_entry_without_mutation() {
    let left = tetra(0.0, 0);
    let right = tetra(0.25, 10);
    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap();
    let budget = general_boolean_output_budget(&left, &right).unwrap();
    let before = bytes(&(&left, &right, &result));
    let token = AtomicBool::new(true);
    for operation in [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ] {
        is_cancelled(general_boolean_result_with_cancellation(
            &left,
            &right,
            operation,
            GeneralBooleanResultLimits::default(),
            &token,
        ));
        is_cancelled(general_boolean_mesh_candidate_with_cancellation(
            &left,
            &right,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
            &token,
        ));
    }
    is_cancelled(general_boolean_output_budget_with_cancellation(
        &left, &right, &token,
    ));
    is_cancelled(general_boolean_output_graph_audit_with_cancellation(
        &result.vertices,
        &result.triangles,
        budget,
        GeneralBooleanOutputLimits::default(),
        &token,
    ));
    is_cancelled(general_boolean_output_audit_with_cancellation(
        &left,
        &right,
        &result,
        GeneralBooleanOutputLimits::default(),
        &token,
    ));
    assert!(token.load(Ordering::Acquire));
    assert_eq!(bytes(&(&left, &right, &result)), before);
}

#[test]
fn source_and_fragment_false_token_paths_preserve_all_serialized_bytes() {
    let left = tetra(0.0, 0);
    let right = tetra(0.25, 10);
    let before = bytes(&(&left, &right));
    let token = AtomicBool::new(false);
    same_bytes(
        general_boolean_ledger(&left, &right, GeneralBooleanLimits::default()).unwrap(),
        general_boolean_ledger_with_cancellation(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            &token,
        )
        .unwrap(),
    );
    for policy in [
        GeneralBooleanSourceAuditPolicy::ReportFindings,
        GeneralBooleanSourceAuditPolicy::RejectFindings,
    ] {
        same_bytes(
            general_boolean_source_audit(
                &left,
                GeneralBooleanOperand::Left,
                GeneralBooleanSourceAuditLimits::default(),
                policy,
            )
            .unwrap(),
            general_boolean_source_audit_with_cancellation(
                &left,
                GeneralBooleanOperand::Left,
                GeneralBooleanSourceAuditLimits::default(),
                policy,
                &token,
            )
            .unwrap(),
        );
    }
    same_bytes(
        general_boolean_solid_qualification(
            &left,
            GeneralBooleanOperand::Left,
            GeneralBooleanSolidLimits::default(),
        )
        .unwrap(),
        general_boolean_solid_qualification_with_cancellation(
            &left,
            GeneralBooleanOperand::Left,
            GeneralBooleanSolidLimits::default(),
            &token,
        )
        .unwrap(),
    );
    let events = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert!(!events.events.is_empty() && !events.segments.is_empty());
    same_bytes(
        events,
        general_boolean_intersection_ledger_with_cancellation(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            &token,
        )
        .unwrap(),
    );
    same_bytes(
        general_boolean_fragment_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            GeneralBooleanFragmentLimits::default(),
        )
        .unwrap(),
        general_boolean_fragment_ledger_with_cancellation(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            GeneralBooleanFragmentLimits::default(),
            &token,
        )
        .unwrap(),
    );
    assert!(!token.load(Ordering::Acquire));
    assert_eq!(bytes(&(&left, &right)), before);
}

#[test]
fn result_and_candidate_false_token_paths_preserve_bytes_for_all_operations() {
    let left = tetra(0.0, 0);
    let right = tetra(0.25, 10);
    let before = bytes(&(&left, &right));
    let token = AtomicBool::new(false);
    for operation in [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ] {
        let result = general_boolean_result(
            &left,
            &right,
            operation,
            GeneralBooleanResultLimits::default(),
        )
        .unwrap();
        same_bytes(
            &result,
            &general_boolean_result_with_cancellation(
                &left,
                &right,
                operation,
                GeneralBooleanResultLimits::default(),
                &token,
            )
            .unwrap(),
        );
        same_bytes(
            general_boolean_mesh_candidate(
                &left,
                &right,
                operation,
                GeneralBooleanMeshCandidateLimits::default(),
            )
            .unwrap(),
            general_boolean_mesh_candidate_with_cancellation(
                &left,
                &right,
                operation,
                GeneralBooleanMeshCandidateLimits::default(),
                &token,
            )
            .unwrap(),
        );
        assert_eq!(bytes(&(&left, &right)), before);
    }
    assert!(!token.load(Ordering::Acquire));
}

#[test]
fn output_false_token_paths_preserve_bytes_and_input_evidence() {
    let left = tetra(0.0, 0);
    let right = tetra(0.25, 10);
    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap();
    let before = bytes(&(&left, &right, &result));
    let token = AtomicBool::new(false);
    let budget = general_boolean_output_budget(&left, &right).unwrap();
    same_bytes(
        budget,
        general_boolean_output_budget_with_cancellation(&left, &right, &token).unwrap(),
    );
    same_bytes(
        general_boolean_output_graph_audit(
            &result.vertices,
            &result.triangles,
            budget,
            GeneralBooleanOutputLimits::default(),
        )
        .unwrap(),
        general_boolean_output_graph_audit_with_cancellation(
            &result.vertices,
            &result.triangles,
            budget,
            GeneralBooleanOutputLimits::default(),
            &token,
        )
        .unwrap(),
    );
    let audit = general_boolean_output_audit_with_cancellation(
        &left,
        &right,
        &result,
        GeneralBooleanOutputLimits::default(),
        &token,
    )
    .unwrap();
    assert!(audit.provenance_checked);
    assert!(!audit.output_geometry_qualified && !audit.propagated_error_certified);
    same_bytes(
        general_boolean_output_audit(
            &left,
            &right,
            &result,
            GeneralBooleanOutputLimits::default(),
        )
        .unwrap(),
        audit,
    );
    assert!(!token.load(Ordering::Acquire));
    assert_eq!(bytes(&(&left, &right, &result)), before);
}
