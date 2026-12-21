use ezee_core::{
    general_boolean_output_audit, general_boolean_propagation_envelope, general_boolean_result,
    GeneralBooleanOutputLimits, GeneralBooleanResultLimits, GeneralBooleanResultOperation, Mesh,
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
        "name": "propagation envelope tetrahedron",
        "vertices": points.iter().enumerate().map(|(i, point)| json!({
            "id": i + 1,
            "position": point,
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(i, vertices)| json!({
            "id": i + 5,
            "vertices": vertices,
        })).collect::<Vec<_>>(),
        "next_component_id": 9,
    }))
    .unwrap()
}

fn audited() -> (
    ezee_core::GeneralBooleanResult,
    ezee_core::GeneralBooleanOutputAudit,
) {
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
    (result, output)
}

#[test]
fn propagation_envelope_is_stable_ordered_and_hard_false() {
    let (result, output) = audited();
    let first = general_boolean_propagation_envelope(
        &result,
        &output,
        [0.0, result.propagated_error_bound],
    )
    .unwrap();
    let second = general_boolean_propagation_envelope(
        &result,
        &output,
        [0.0, result.propagated_error_bound],
    )
    .unwrap();
    assert_eq!(first, second);
    assert!(first.complete);
    assert!(!first.certified);
    assert!(!first.publication_ready);
    assert!(!first.mutation_ready);
    assert!(first.aggregate_interval[0] <= first.aggregate_interval[1]);
    assert!(first
        .missing_proof_reasons
        .contains(&"robust_predicate_enclosure".to_owned()));
}

#[test]
fn propagation_envelope_rejects_invalid_and_overflowing_witnesses() {
    let (result, output) = audited();
    let error = general_boolean_propagation_envelope(&result, &output, [1.0, 0.0])
        .unwrap_err()
        .to_string();
    assert!(error.contains("construction interval"));

    let mut non_finite_result = result.clone();
    non_finite_result.stitching_error_bound = f64::NAN;
    assert!(
        general_boolean_propagation_envelope(&non_finite_result, &output, [0.0, 1.0],)
            .unwrap_err()
            .to_string()
            .contains("stitching interval")
    );

    let mut non_finite_output = output.clone();
    non_finite_output.max_roundtrip_interval_bound = f64::NAN;
    assert!(
        general_boolean_propagation_envelope(&result, &non_finite_output, [0.0, 1.0],)
            .unwrap_err()
            .to_string()
            .contains("output interval")
    );

    let mut overflowing_result = result;
    overflowing_result.stitching_error_bound = f64::MAX;
    assert!(
        general_boolean_propagation_envelope(&overflowing_result, &output, [0.0, f64::MAX],)
            .unwrap_err()
            .to_string()
            .contains("overflow")
    );
}
