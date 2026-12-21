use ezee_core::{
    general_boolean_result, general_boolean_result_with_cancellation, GeneralBooleanResult,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, GeneralBooleanResultVertexKind,
    Mesh,
};
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn tetrahedron(offset: f32) -> Mesh {
    let base = [
        [offset, offset, offset],
        [2.0 + offset, offset, offset],
        [offset, 2.0 + offset, offset],
        [offset, offset, 2.0 + offset],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name":"result-tetrahedron",
        "vertices":base.into_iter().enumerate().map(|(index,position)|json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces":faces.into_iter().enumerate().map(|(index,vertices)|json!({"id":index+5,"vertices":vertices,"material_slot":index})).collect::<Vec<_>>(),
        "uv0":{},"corner_normals":{},"next_component_id":9
    })).unwrap()
}

fn run(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
) -> GeneralBooleanResult {
    general_boolean_result(
        left,
        right,
        operation,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap()
}

#[test]
fn analytic_tetra_result_operations_are_closed_and_keep_truth_table_metadata() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let union = run(&left, &right, GeneralBooleanResultOperation::Union);
    let intersection = run(&left, &right, GeneralBooleanResultOperation::Intersection);
    let difference = run(&left, &right, GeneralBooleanResultOperation::Difference);
    for (result, operation) in [
        (&union, GeneralBooleanResultOperation::Union),
        (&intersection, GeneralBooleanResultOperation::Intersection),
        (&difference, GeneralBooleanResultOperation::Difference),
    ] {
        assert!(result.complete);
        assert!(result.closed_topology_checked);
        assert!(result.shell_containment_checked);
        assert!(!result.output_geometry_qualified);
        assert_eq!(result.operation, operation);
        assert!(!result.triangles.is_empty());
        assert_eq!(
            result.triangles.len(),
            result
                .decisions
                .iter()
                .filter(|decision| decision.retained)
                .count()
        );
        assert!(result.triangles.iter().all(|triangle| triangle
            .vertices
            .iter()
            .all(|vertex| (*vertex as usize) < result.vertices.len())));
        assert!(result
            .vertices
            .iter()
            .any(|vertex| matches!(vertex.kind, GeneralBooleanResultVertexKind::Event(_))));
        assert!(
            result.signed_volume.is_finite()
                && result.signed_volume > result.volume_error_bound * 8.0
        );
    }
    assert!(intersection.signed_volume < union.signed_volume);
    assert!(difference.signed_volume < union.signed_volume);
    assert!(difference
        .triangles
        .iter()
        .any(|triangle| triangle.reversed));
    assert!((intersection.signed_volume - 125.0 / 384.0).abs() < 1.0e-10);
    assert!((union.signed_volume - 899.0 / 384.0).abs() < 1.0e-10);
    assert!((difference.signed_volume - 129.0 / 128.0).abs() < 1.0e-10);
}

#[test]
fn result_is_deterministic_and_sources_remain_unchanged() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let first = run(&left, &right, GeneralBooleanResultOperation::Difference);
    let second = run(&left, &right, GeneralBooleanResultOperation::Difference);
    assert_eq!(first, second);
    assert_eq!(
        before,
        (
            serde_json::to_vec(&left).unwrap(),
            serde_json::to_vec(&right).unwrap()
        )
    );
}

#[test]
fn cancellation_is_checked_before_publication_and_preserves_sources() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let token = AtomicBool::new(true);
    let error = general_boolean_result_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultLimits::default(),
        &token,
    )
    .unwrap_err();
    assert!(error.to_string().contains("cancel"));
    assert_eq!(
        before,
        (
            serde_json::to_vec(&left).unwrap(),
            serde_json::to_vec(&right).unwrap()
        )
    );
}

#[test]
fn cap_minus_one_rejects_before_result_escapes() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let baseline = run(&left, &right, GeneralBooleanResultOperation::Union);
    let limits = GeneralBooleanResultLimits {
        max_output_triangles: baseline.triangles.len().saturating_sub(1).max(1),
        ..GeneralBooleanResultLimits::default()
    };
    let error = general_boolean_result(&left, &right, GeneralBooleanResultOperation::Union, limits)
        .unwrap_err();
    assert!(error.to_string().contains("output-triangle"));
}

#[test]
fn qualified_empty_intersection_is_an_explicit_failure() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(5.0);
    let error = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("empty result"));
    let identical = tetrahedron(0.0);
    let error = general_boolean_result(
        &identical,
        &identical,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("coplanar") || error.to_string().contains("tangent"));
}
