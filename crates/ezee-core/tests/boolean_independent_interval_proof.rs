//! Independent cross-check of the diagnostic propagation envelope.
//!
//! The production envelope is intentionally treated as an opaque result here:
//! the expected upper bound is recomputed from raw result/output witnesses in
//! this test, so a regression that changes both the helper and its test would
//! still be visible.  This remains an engineering cross-check, not a proof
//! certificate; all publication and mutation flags stay closed.

use ezee_core::{
    general_boolean_output_audit, general_boolean_propagation_envelope, general_boolean_result,
    GeneralBooleanOutputLimits, GeneralBooleanResultLimits, GeneralBooleanResultOperation, Mesh,
};
use serde_json::json;

fn tetrahedron(side: f32, offset: f32, name: &str) -> Mesh {
    let points = [
        [offset, offset, offset],
        [offset + side, offset, offset],
        [offset, offset + side, offset],
        [offset, offset, offset + side],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": name,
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

fn audited(
    operation: GeneralBooleanResultOperation,
) -> (
    ezee_core::GeneralBooleanResult,
    ezee_core::GeneralBooleanOutputAudit,
) {
    let left = tetrahedron(2.0, 0.0, "independent left");
    let right = tetrahedron(2.0, 0.25, "independent right");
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
    (result, output)
}

fn independent_classification_upper(result: &ezee_core::GeneralBooleanResult) -> f64 {
    let mut magnitude = 0.0_f64;
    for vertex in &result.vertices {
        for coordinate in vertex.point {
            magnitude = magnitude.max(coordinate.abs());
        }
    }
    for decision in &result.decisions {
        for coordinate in decision.sample {
            magnitude = magnitude.max(coordinate.abs());
        }
        for coordinate in decision.barycentric_sample {
            magnitude = magnitude.max(coordinate.abs());
        }
    }
    let multiplier = match result.operation {
        GeneralBooleanResultOperation::Difference => 2.0,
        GeneralBooleanResultOperation::Union | GeneralBooleanResultOperation::Intersection => 1.0,
    };
    let decision_count = result.decisions.len().max(1) as f64;
    result.classification_error_bound
        + 2048.0 * f64::EPSILON * (1.0 + magnitude) * multiplier * decision_count
}

fn independent_output_upper(output: &ezee_core::GeneralBooleanOutputAudit) -> f64 {
    output
        .max_roundtrip_interval_bound
        .max(output.max_vertex_separation_interval_width)
        .max(output.max_triangle_altitude_interval_width)
}

fn independent_sum(components: [f64; 5]) -> f64 {
    components.into_iter().fold(0.0, |sum, component| {
        let raw = sum + component;
        raw + (raw.abs() + 1.0) * f64::EPSILON
    })
}

#[test]
fn independently_recomputed_bound_is_contained_and_deterministic() {
    let (result, output) = audited(GeneralBooleanResultOperation::Difference);
    let construction = [0.0, result.propagated_error_bound];
    let first = general_boolean_propagation_envelope(&result, &output, construction).unwrap();
    let second = general_boolean_propagation_envelope(&result, &output, construction).unwrap();
    assert_eq!(first.digest, second.digest);
    assert_eq!(first, second);

    let independent = independent_sum([
        independent_classification_upper(&result),
        construction[1],
        result.stitching_error_bound,
        result.volume_error_bound,
        independent_output_upper(&output),
    ]);
    assert!(first.aggregate_interval[1].is_finite());
    assert!(first.aggregate_interval[1] >= independent);
    assert!(!first.certified);
    assert!(!first.publication_ready);
    assert!(!first.mutation_ready);
}

#[test]
fn independent_raw_witnesses_are_monotonic_and_operation_aware() {
    let (difference, output) = audited(GeneralBooleanResultOperation::Difference);
    let baseline = general_boolean_propagation_envelope(
        &difference,
        &output,
        [0.0, difference.propagated_error_bound],
    )
    .unwrap();
    let expanded = general_boolean_propagation_envelope(
        &difference,
        &output,
        [0.0, difference.propagated_error_bound + 1.0],
    )
    .unwrap();
    assert!(expanded.aggregate_interval[1] > baseline.aggregate_interval[1]);

    for operation in [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ] {
        let (result, output) = audited(operation);
        let envelope = general_boolean_propagation_envelope(
            &result,
            &output,
            [0.0, result.propagated_error_bound],
        )
        .unwrap();
        assert_eq!(envelope.missing_proof_reasons, {
            let mut reasons = envelope.missing_proof_reasons.clone();
            reasons.sort();
            reasons.dedup();
            reasons
        });
        assert!(!envelope.certified);
        assert!(!envelope.publication_ready);
        assert!(!envelope.mutation_ready);
        assert!(
            envelope.aggregate_interval[1]
                >= independent_sum([
                    independent_classification_upper(&result),
                    result.propagated_error_bound,
                    result.stitching_error_bound,
                    result.volume_error_bound,
                    independent_output_upper(&output),
                ])
        );
    }
}
