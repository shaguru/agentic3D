//! G2 numerical-boundary checks for the diagnostic Boolean evaluator.
//!
//! These cases intentionally sit at the edge of the declared f32 source
//! domain. They prove that the bounded evaluator either returns a finite,
//! explicitly unqualified result or rejects the case with a stable diagnostic;
//! they do not authorize publication or scene mutation.

use ezee_core::{
    general_boolean_result, general_boolean_solid_qualification, GeneralBooleanOperand,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, GeneralBooleanSolidLimits, Mesh,
};
use serde_json::json;

fn tetra(name: &str, side: f32, offset: [f32; 3]) -> Mesh {
    let [x, y, z] = offset;
    let positions = [
        [x, y, z],
        [x + side, y, z],
        [x, y + side, z],
        [x, y, z + side],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": name,
        "vertices": positions.iter().enumerate().map(|(index, position)|
            json!({"id": index + 1, "position": position})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, vertices)|
            json!({"id": index + 5, "vertices": vertices})).collect::<Vec<_>>(),
        "uv0": {},
        "corner_normals": {},
        "next_component_id": 9,
    }))
    .expect("boundary tetrahedron should deserialize")
}

fn sliver_tetra() -> Mesh {
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0e-14],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": "near-parallel",
        "vertices": positions.iter().enumerate().map(|(index, position)|
            json!({"id": index + 1, "position": position})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, vertices)|
            json!({"id": index + 5, "vertices": vertices})).collect::<Vec<_>>(),
        "uv0": {},
        "corner_normals": {},
        "next_component_id": 9,
    }))
    .expect("sliver tetrahedron should deserialize")
}

#[test]
fn finite_f32_extremes_are_checked_without_panic_or_false_publication() {
    let cases = [
        ("minimum-positive", f32::from_bits(1)),
        ("minimum-normal", f32::MIN_POSITIVE),
        ("unit", 1.0),
        ("maximum-finite", f32::MAX),
    ];
    for (name, side) in cases {
        let left = tetra(name, side, [0.0; 3]);
        let offset = if side > f32::MAX / 2.0 {
            [0.0; 3]
        } else {
            [side * 0.25; 3]
        };
        let right = tetra("boundary-right", side, offset);
        let before = serde_json::to_vec(&(&left, &right)).expect("source serialization");
        let result = general_boolean_result(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            GeneralBooleanResultLimits::default(),
        );
        match result {
            Ok(result) => {
                assert!(result.complete, "{name}: result must be complete");
                assert!(result.signed_volume.is_finite(), "{name}: signed volume");
                assert!(
                    result.propagated_error_bound.is_finite(),
                    "{name}: error bound"
                );
                assert!(result.propagated_error_checked, "{name}: checked witness");
                assert!(
                    !result.output_geometry_qualified,
                    "{name}: publication gate"
                );
            }
            Err(error) => {
                let message = error.to_string();
                assert!(!message.is_empty(), "{name}: stable diagnostic");
            }
        }
        assert_eq!(
            serde_json::to_vec(&(&left, &right)).expect("source serialization after evaluation"),
            before,
            "{name}: source mutation",
        );
    }
}

#[test]
fn near_degenerate_volume_is_rejected_by_checked_solid_qualification() {
    // The fourth point is almost coplanar with the base. The source surface
    // remains finite, but its signed volume cannot clear the geometric floor.
    let mesh = sliver_tetra();
    let before = serde_json::to_vec(&mesh).expect("source serialization");
    let error = general_boolean_solid_qualification(
        &mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .expect_err("near-degenerate shell must refuse qualification");
    assert!(
        error.to_string().contains("ambiguous")
            || error.to_string().contains("degenerate")
            || error.to_string().contains("zero"),
        "unexpected near-parallel diagnostic: {error}"
    );
    assert_eq!(
        serde_json::to_vec(&mesh).expect("source serialization after qualification"),
        before
    );
}

#[test]
fn checked_accounting_rejects_zero_and_invalid_ray_attempt_limits() {
    let left = tetra("limits-left", 2.0, [0.0; 3]);
    let right = tetra("limits-right", 2.0, [0.25; 3]);
    let defaults = GeneralBooleanResultLimits::default();

    let zero = GeneralBooleanResultLimits {
        max_geometry_bytes: 0,
        ..defaults
    };
    let zero_error =
        general_boolean_result(&left, &right, GeneralBooleanResultOperation::Union, zero)
            .expect_err("zero geometry budget must refuse before construction");
    assert!(zero_error.to_string().contains("limits must be positive"));

    let too_many_attempts = GeneralBooleanResultLimits {
        max_ray_attempts_per_sample: 17,
        ..defaults
    };
    let attempts_error = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        too_many_attempts,
    )
    .expect_err("ray-attempt budget above the fixed sequence must refuse");
    assert!(attempts_error
        .to_string()
        .contains("ray attempts at most sixteen"));
}
