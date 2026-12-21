//! Output-envelope audit for the disposable Boolean candidate boundary.
//!
//! This test deliberately stays at the existing output-audit API. It checks
//! every declared f64/f32 witness and records the still-open proof boundaries
//! without inventing a publication or mutation path.

use ezee_core::{
    general_boolean_mesh_candidate, general_boolean_output_audit,
    general_boolean_output_graph_audit, GeneralBooleanMeshCandidateLimits,
    GeneralBooleanOutputLimits, GeneralBooleanResultOperation, Mesh,
};
use serde_json::json;

fn tetrahedron(side: f32, offset: f32, seed: u32) -> Mesh {
    let points = [
        [offset, offset, offset],
        [offset + side, offset, offset],
        [offset, offset + side, offset],
        [offset, offset, offset + side],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": format!("output envelope tetrahedron {seed}"),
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
    .expect("tetrahedron should deserialize")
}

fn sources() -> (Mesh, Mesh) {
    (tetrahedron(2.0, 0.0, 1), tetrahedron(2.0, 0.25, 2))
}

fn missing_proofs(audit: &ezee_core::GeneralBooleanOutputAudit) -> Vec<String> {
    let mut reasons = Vec::new();
    if !audit.propagated_error_certified {
        reasons.push("propagated_error_certified".to_owned());
    }
    if !audit.output_geometry_qualified {
        reasons.push("output_geometry_qualified".to_owned());
    }
    if !audit.provenance_checked {
        reasons.push("provenance_checked".to_owned());
    }
    reasons.sort();
    reasons
}

#[test]
fn output_envelope_covers_f64_f32_features_and_remains_diagnostic() {
    let (left, right) = sources();
    let mut previous = None;
    for operation in [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ] {
        let candidate = general_boolean_mesh_candidate(
            &left,
            &right,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap_or_else(|error| panic!("{operation:?} candidate rejected: {error}"));
        let audit = &candidate.output_audit;
        assert!(candidate.complete);
        assert!(audit.complete);
        assert!(audit.f64_finite_checked);
        assert!(audit.f64_topology_checked);
        assert!(audit.f64_embedding_checked);
        assert!(audit.f32_finite_checked);
        assert!(audit.f32_roundtrip_checked);
        assert!(audit.roundtrip_interval_checked);
        assert!(audit.vertex_separation_interval_checked);
        assert!(audit.triangle_altitude_interval_checked);
        assert!(audit.f32_topology_checked);
        assert!(audit.feature_separation_checked);
        assert!(audit.provenance_checked);
        assert!(audit.triangle_orientation_interval_checked);
        assert_eq!(audit.positions_f32.len(), candidate.result.vertices.len());
        assert!(audit.max_roundtrip_error.is_finite());
        assert!(audit.max_roundtrip_interval_bound.is_finite());
        assert!(audit.min_vertex_separation_lower_bound.is_finite());
        assert!(audit.max_vertex_separation_interval_width.is_finite());
        assert!(audit.min_triangle_altitude_lower_bound.is_finite());
        assert!(audit.max_triangle_altitude_interval_width.is_finite());
        assert!(audit.min_vertex_face_separation_lower_bound.is_finite());
        assert!(audit.min_edge_edge_separation_lower_bound.is_finite());
        assert!(audit.min_triangle_orientation_lower_bound.is_finite());
        assert!(!audit.propagated_error_certified);
        assert!(!audit.output_geometry_qualified);
        assert!(!candidate.output_geometry_qualified);
        let reasons = missing_proofs(audit);
        assert_eq!(reasons, {
            let mut expected = vec![
                "output_geometry_qualified".to_owned(),
                "propagated_error_certified".to_owned(),
            ];
            expected.sort();
            expected
        });
        if let Some(previous) = previous {
            assert_ne!(previous, serde_json::to_string(audit).unwrap());
        }
        previous = Some(serde_json::to_string(audit).unwrap());
    }
}

#[test]
fn output_envelope_rejects_malformed_overflow_and_budget_witnesses() {
    let (left, right) = sources();
    let result = ezee_core::general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanOutputLimits::default().result,
    )
    .unwrap();
    let budget = ezee_core::general_boolean_output_budget(&left, &right).unwrap();

    let mut malformed = result.clone();
    malformed.vertices[0].point[0] = f64::NAN;
    let error = general_boolean_output_graph_audit(
        &malformed.vertices,
        &malformed.triangles,
        budget,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("finite"));

    let mut overflow = result.clone();
    overflow.vertices[0].point = [f64::MAX; 3];
    let error = general_boolean_output_graph_audit(
        &overflow.vertices,
        &overflow.triangles,
        budget,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("overflow")
            || error.to_string().contains("finite")
            || error.to_string().contains("represented"),
        "unexpected overflow refusal: {error}"
    );

    let restrictive = GeneralBooleanOutputLimits {
        max_feature_tests: 0,
        ..GeneralBooleanOutputLimits::default()
    };
    let error = general_boolean_output_audit(&left, &right, &result, restrictive).unwrap_err();
    assert!(error.to_string().contains("budget") || error.to_string().contains("limit"));
}
