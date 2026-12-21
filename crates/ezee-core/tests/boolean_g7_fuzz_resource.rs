//! Deterministic bounded G7 robustness and resource evidence.
//!
//! This is a fixed-seed campaign, not coverage-guided fuzzing, sanitizer
//! qualification, or a wall-clock/RSS claim. Every case has a small geometry
//! budget and records deterministic refusal, cancellation, or diagnostic
//! output while publication and mutation gates remain closed.

use ezee_core::{
    general_boolean_mesh_candidate, general_boolean_mesh_candidate_with_cancellation,
    general_boolean_result, general_boolean_result_with_cancellation, ComponentId,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    Mesh,
};
use serde::Serialize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

const FIXED_SEED: u64 = 0x7f31_9a4d_2c88_15e3;
const MAX_CASES: usize = 24;
const MAX_SERIALIZED_CASE_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}

fn tetrahedron(seed: u64, scale: f32, offset: [f32; 3]) -> Mesh {
    let side = 1.0 + (seed % 3) as f32;
    let [ox, oy, oz] = offset;
    let points = [
        [ox, oy, oz],
        [ox + side * scale, oy, oz],
        [ox, oy + side * scale, oz],
        [ox, oy, oz + side * scale],
    ];
    let faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    serde_json::from_value(serde_json::json!({
        "name": format!("g7-{seed:016x}"),
        "vertices": points.iter().enumerate().map(|(index, position)| {
            serde_json::json!({"id": index + 1, "position": position})
        }).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, corners)| {
            serde_json::json!({"id": index + 5, "vertices": corners.map(|corner| corner + 1)})
        }).collect::<Vec<_>>(),
        "next_component_id": 9,
    }))
    .expect("bounded tetrahedron fixture deserializes")
}

fn operation(index: usize) -> GeneralBooleanResultOperation {
    match index % 3 {
        0 => GeneralBooleanResultOperation::Union,
        1 => GeneralBooleanResultOperation::Intersection,
        _ => GeneralBooleanResultOperation::Difference,
    }
}

fn bounded_result_limits() -> GeneralBooleanResultLimits {
    GeneralBooleanResultLimits {
        max_fragment_classifications: 16_384,
        max_sample_triangle_tests: 65_536,
        max_ray_triangle_tests: 65_536,
        max_output_vertices: 16_384,
        max_output_triangles: 16_384,
        max_topology_tests: 65_536,
        max_shell_containment_tests: 4_096,
        max_geometry_bytes: 8 * 1024 * 1024,
        ..GeneralBooleanResultLimits::default()
    }
}

fn bytes<T: Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).expect("finite campaign values serialize")
}

fn fingerprint(mesh: &Mesh) -> String {
    // Debug formatting preserves NaN and infinity bit patterns for this
    // immutability witness, while JSON intentionally rejects non-finite data.
    format!("{mesh:?}")
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Success(Vec<u8>),
    Refused(String),
    Panicked,
}

fn result_outcome(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanResultLimits,
) -> Outcome {
    match catch_unwind(AssertUnwindSafe(|| {
        general_boolean_result(left, right, operation, limits).map(|result| {
            assert!(result.complete);
            assert!(result.propagated_error_checked);
            assert!(!result.output_geometry_qualified);
            Outcome::Success(bytes(&result))
        })
    })) {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(error)) => Outcome::Refused(error.to_string()),
        Err(_) => Outcome::Panicked,
    }
}

fn assert_no_panic_and_same_outcome(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanResultLimits,
) -> Outcome {
    let before = (fingerprint(left), fingerprint(right));
    let first = result_outcome(left, right, operation, limits);
    let second = result_outcome(left, right, operation, limits);
    assert_ne!(first, Outcome::Panicked);
    assert_eq!(first, second);
    assert_eq!(fingerprint(left), before.0);
    assert_eq!(fingerprint(right), before.1);
    if let Outcome::Success(serialized) = &first {
        assert!(serialized.len() <= MAX_SERIALIZED_CASE_BYTES);
    }
    first
}

#[test]
fn seeded_extreme_scales_and_operations_are_panic_free_and_replay_stable() {
    let scales = [f32::MIN_POSITIVE, 1.0e-6, 1.0, 1.0e6, 1.0e18, 1.0e30];
    let mut rng = SplitMix64(FIXED_SEED);
    let limits = bounded_result_limits();
    let mut accepted = 0;
    let mut refused = 0;
    for case in 0..MAX_CASES {
        let seed = rng.next();
        let scale = scales[case % scales.len()];
        let left = tetrahedron(seed, scale, [0.0, 0.0, 0.0]);
        let separation = if case % 4 == 0 {
            5.0 * scale
        } else {
            0.25 * scale
        };
        let right = tetrahedron(
            seed ^ 0xfeed_face,
            scale,
            [separation, 0.125 * scale, -0.25 * scale],
        );
        let outcome = assert_no_panic_and_same_outcome(&left, &right, operation(case), limits);
        match outcome {
            Outcome::Success(_) => accepted += 1,
            Outcome::Refused(_) => refused += 1,
            Outcome::Panicked => unreachable!("panic outcome was rejected above"),
        }
    }
    assert!(accepted > 0, "campaign accepted no finite bounded cases");
    assert!(refused > 0, "campaign exercised no conservative refusals");
}

#[test]
fn malformed_and_nonfinite_mutations_refuse_without_source_changes() {
    let right = tetrahedron(FIXED_SEED ^ 1, 1.0, [0.25, 0.0, 0.0]);
    let limits = bounded_result_limits();
    for variant in 0..8 {
        let mut left = tetrahedron(FIXED_SEED ^ variant as u64, 1.0, [0.0, 0.0, 0.0]);
        match variant {
            0 => left.vertices[0].position[0] = f32::NAN,
            1 => left.vertices[0].position[1] = f32::INFINITY,
            2 => left.vertices[0].position[2] = f32::NEG_INFINITY,
            3 => left.vertices[1].id = left.vertices[0].id,
            4 => left.faces[0].vertices[0] = ComponentId(u64::MAX),
            5 => left.faces[0].vertices[0] = left.faces[0].vertices[1],
            6 => left.faces[0].vertices.clear(),
            7 => {
                let mut value = serde_json::to_value(&left).expect("mesh serializes");
                value["next_component_id"] = serde_json::json!(0);
                left = serde_json::from_value(value).expect("malformed mesh deserializes");
            }
            _ => unreachable!(),
        }
        let before_left = fingerprint(&left);
        let outcome = assert_no_panic_and_same_outcome(&left, &right, operation(variant), limits);
        assert!(matches!(outcome, Outcome::Refused(_)));
        assert_eq!(fingerprint(&left), before_left);
    }
}

#[test]
fn cancellation_and_geometry_limits_are_deterministic_and_nonpublishing() {
    let left = tetrahedron(FIXED_SEED, 1.0, [0.0, 0.0, 0.0]);
    let right = tetrahedron(FIXED_SEED ^ 2, 1.0, [0.25, 0.0, 0.0]);
    let before = (left.clone(), right.clone());
    let token = AtomicBool::new(true);
    for index in 0..3 {
        let first = general_boolean_result_with_cancellation(
            &left,
            &right,
            operation(index),
            bounded_result_limits(),
            &token,
        )
        .unwrap_err()
        .to_string();
        let second = general_boolean_result_with_cancellation(
            &left,
            &right,
            operation(index),
            bounded_result_limits(),
            &token,
        )
        .unwrap_err()
        .to_string();
        assert_eq!(first, second);
        assert!(first.contains("cancel"));
    }
    assert!(token.load(Ordering::Acquire));
    assert_eq!(left, before.0);
    assert_eq!(right, before.1);

    let mut tiny = bounded_result_limits();
    tiny.max_geometry_bytes = 1;
    let first = result_outcome(&left, &right, GeneralBooleanResultOperation::Union, tiny);
    let second = result_outcome(&left, &right, GeneralBooleanResultOperation::Union, tiny);
    assert_eq!(first, second);
    assert!(matches!(first, Outcome::Refused(_)));

    let bounded_result = bounded_result_limits();
    let mut candidate_limits = GeneralBooleanMeshCandidateLimits {
        result: bounded_result,
        output: ezee_core::GeneralBooleanOutputLimits {
            result: bounded_result,
            ..ezee_core::GeneralBooleanOutputLimits::default()
        },
        ..GeneralBooleanMeshCandidateLimits::default()
    };
    candidate_limits.max_geometry_bytes = 1;
    let candidate = catch_unwind(AssertUnwindSafe(|| {
        general_boolean_mesh_candidate(
            &left,
            &right,
            GeneralBooleanResultOperation::Union,
            candidate_limits,
        )
    }))
    .expect("candidate budget path must not panic");
    assert!(candidate.is_err());

    let mut cancelled_candidate_limits = candidate_limits;
    cancelled_candidate_limits.max_geometry_bytes = 8 * 1024 * 1024;
    let cancelled = general_boolean_mesh_candidate_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        cancelled_candidate_limits,
        &token,
    );
    assert!(cancelled.is_err());
    assert_eq!(left, before.0);
    assert_eq!(right, before.1);
}

#[test]
fn campaign_constants_are_explicitly_bounded() {
    assert!(std::hint::black_box(MAX_CASES) <= 64);
    assert!(std::hint::black_box(MAX_SERIALIZED_CASE_BYTES) <= 256 * 1024);
}
