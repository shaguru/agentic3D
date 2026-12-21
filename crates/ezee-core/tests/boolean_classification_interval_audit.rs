use ezee_core::{
    general_boolean_result, GeneralBooleanResultLimits, GeneralBooleanResultOperation, Mesh,
};
use serde_json::json;

fn tetrahedron(side: f32, offset: f32) -> Mesh {
    let positions = [
        [offset; 3],
        [side + offset, offset, offset],
        [offset, side + offset, offset],
        [offset, offset, side + offset],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": "classification interval",
        "vertices": positions.iter().enumerate().map(|(i, p)|
            json!({"id": i + 1, "position": p})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(i, v)|
            json!({"id": i + 5, "vertices": v})).collect::<Vec<_>>(),
        "next_component_id": 9
    }))
    .unwrap()
}

fn result() -> ezee_core::GeneralBooleanResult {
    general_boolean_result(
        &tetrahedron(6.0, 0.0),
        &tetrahedron(1.0, 1.0),
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap()
}

#[test]
fn classification_interval_is_deterministic_and_operation_aware() {
    let difference = result();
    let first = difference.classification_interval_audit().unwrap();
    let second = difference.classification_interval_audit().unwrap();
    assert_eq!(first, second);
    assert!(first.complete);
    assert!(!first.certified);
    assert!(!first.publication_ready);
    assert!(!first.mutation_ready);
    assert_eq!(first.operation_multiplier, 2.0);
    assert!(first.interval[0] <= first.interval[1]);
    assert!(first
        .reasons
        .iter()
        .any(|reason| reason.contains("robust predicate")));

    let mut union = difference.clone();
    union.operation = GeneralBooleanResultOperation::Union;
    let union_audit = union.classification_interval_audit().unwrap();
    assert_eq!(union_audit.operation_multiplier, 1.0);
    assert!(first.interval[1] >= union_audit.interval[1]);
}

#[test]
fn classification_interval_rejects_non_finite_and_overflowing_witnesses() {
    let mut non_finite = result();
    non_finite.classification_error_bound = f64::NAN;
    let error = non_finite.classification_interval_audit().unwrap_err();
    assert!(error.to_string().contains("not finite"));

    let mut decision_non_finite = result();
    decision_non_finite.decisions[0].sample[0] = f64::NAN;
    let error = decision_non_finite
        .classification_interval_audit()
        .unwrap_err();
    assert!(error.to_string().contains("decision witness"));

    let mut overflowing = result();
    overflowing.vertices[0].point = [f64::MAX; 3];
    let error = overflowing.classification_interval_audit().unwrap_err();
    assert!(error.to_string().contains("overflow"));
}
