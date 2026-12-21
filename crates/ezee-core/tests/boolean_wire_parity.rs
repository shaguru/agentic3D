//! A fixture from the real Rust producer, consumed unchanged by Python/MCP.
//!
//! Set EZEE_UPDATE_PROPAGATION_WIRE_FIXTURE=1 to refresh the reviewed fixture
//! when the Rust wire contract deliberately changes. Normal runs compare the
//! field contract and bounded f64 witnesses (the general kernel can vary by a
//! few ulps when its independent event accumulation order changes).

use ezee_core::{
    general_boolean_output_audit, general_boolean_propagation_envelope, general_boolean_result,
    GeneralBooleanOutputLimits, GeneralBooleanPropagationEnvelope, GeneralBooleanResultLimits,
    GeneralBooleanResultOperation, Mesh,
};
use serde_json::{json, Value};
use std::path::PathBuf;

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

fn fixture_envelopes() -> Vec<GeneralBooleanPropagationEnvelope> {
    let left = tetrahedron(2.0, 0.0, "wire left");
    let right = tetrahedron(2.0, 0.25, "wire right");
    [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ]
    .into_iter()
    .map(|operation| {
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
        general_boolean_propagation_envelope(&result, &output, [0.0, result.propagated_error_bound])
            .unwrap()
    })
    .collect()
}

#[test]
fn real_rust_envelopes_match_the_python_mcp_wire_fixture() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../python/tests/fixtures/propagation_envelope_rust_v1.json");
    let envelopes = fixture_envelopes();
    let actual = serde_json::to_value(&envelopes).unwrap();
    if std::env::var("EZEE_UPDATE_PROPAGATION_WIRE_FIXTURE").as_deref() == Ok("1") {
        std::fs::write(
            &path,
            format!("{}\n", serde_json::to_string_pretty(&actual).unwrap()),
        )
        .unwrap();
    }
    let fixture: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let expected = fixture.as_array().unwrap();
    let current = actual.as_array().unwrap();
    assert_eq!(
        expected.len(),
        current.len(),
        "Rust wire fixture operation count drifted"
    );
    for ((serialized, current_serialized), envelope) in expected.iter().zip(current).zip(envelopes)
    {
        assert_eq!(serialized["operation"], current_serialized["operation"]);
        for name in [
            "classification_interval",
            "construction_interval",
            "stitching_interval",
            "volume_interval",
            "output_interval",
            "aggregate_interval",
        ] {
            let expected_interval = serialized[name].as_array().unwrap();
            let current_interval = current_serialized[name].as_array().unwrap();
            assert_eq!(expected_interval.len(), 2);
            assert_eq!(current_interval.len(), 2);
            for (expected_value, current_value) in expected_interval.iter().zip(current_interval) {
                let expected_value = expected_value.as_f64().unwrap();
                let current_value = current_value.as_f64().unwrap();
                let tolerance = 1.0e-12 * (1.0 + expected_value.abs());
                assert!(
                    (expected_value - current_value).abs() <= tolerance,
                    "{name} drifted beyond tolerance: {expected_value:?} vs {current_value:?}"
                );
            }
        }
        for name in [
            "version",
            "complete",
            "certified",
            "publication_ready",
            "mutation_ready",
            "missing_proof_reasons",
            "digest",
        ] {
            assert_eq!(
                serialized[name], current_serialized[name],
                "Rust wire field {name} drifted"
            );
        }
        let roundtrip: GeneralBooleanPropagationEnvelope =
            serde_json::from_value(serialized.clone()).unwrap();
        assert_eq!(roundtrip.operation, envelope.operation);
        assert_eq!(roundtrip.digest, envelope.digest);
        assert_eq!(
            roundtrip.missing_proof_reasons,
            envelope.missing_proof_reasons
        );
        assert_eq!(roundtrip.complete, envelope.complete);
        assert!((0..2).all(|index| {
            roundtrip.aggregate_interval[index].is_finite()
                && roundtrip.aggregate_interval[index] >= 0.0
        }));
        assert!(roundtrip.aggregate_interval[0] <= roundtrip.aggregate_interval[1]);
        let component_upper: f64 = [
            roundtrip.classification_interval[1],
            roundtrip.construction_interval[1],
            roundtrip.stitching_interval[1],
            roundtrip.volume_interval[1],
            roundtrip.output_interval[1],
        ]
        .into_iter()
        .sum();
        assert!(roundtrip.aggregate_interval[1] >= component_upper);
        assert!(envelope.complete);
        assert!(!envelope.missing_proof_reasons.is_empty());
        assert!(!envelope.certified);
        assert!(!envelope.publication_ready);
        assert!(!envelope.mutation_ready);
        assert!(serialized.get("checks").is_none());
        assert!(serialized.get("missing_proofs").is_none());
    }
}
