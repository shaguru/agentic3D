//! Follow-on G7 evidence for repeated bounded execution.
//!
//! This campaign is intentionally small and deterministic. It exercises the
//! same public diagnostic boundaries repeatedly, checks serialized replay, and
//! verifies that tightening weighted work budgets refuses without changing the
//! source meshes. It is resource accounting evidence, not a wall-clock, RSS,
//! sanitizer, or coverage-guided fuzzing claim.

use ezee_core::{
    general_boolean_result, general_boolean_result_with_cancellation, GeneralBooleanResult,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, Mesh,
};
use serde::Serialize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

const SEED: u64 = 0x2f4a_8d11_3b77_c905;
const ROUNDS: usize = 3;
const CASES_PER_ROUND: usize = 8;
const MAX_SERIALIZED_BYTES: usize = 128 * 1024;
const MAX_GEOMETRY_BYTES: usize = 8 * 1024 * 1024;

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
        "name": format!("g7-sustained-{seed:016x}"),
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

fn limits() -> GeneralBooleanResultLimits {
    GeneralBooleanResultLimits {
        max_fragment_classifications: 16_384,
        max_sample_triangle_tests: 65_536,
        max_ray_triangle_tests: 65_536,
        max_output_vertices: 16_384,
        max_output_triangles: 16_384,
        max_topology_tests: 65_536,
        max_shell_containment_tests: 4_096,
        max_geometry_bytes: MAX_GEOMETRY_BYTES,
        ..GeneralBooleanResultLimits::default()
    }
}

fn bytes<T: Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).expect("finite diagnostic values serialize")
}

fn fingerprint(mesh: &Mesh) -> String {
    format!("{mesh:?}")
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Success(Vec<u8>),
    Refused(String),
}

fn outcome(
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
            assert!(result.geometry_bytes <= limits.max_geometry_bytes);
            assert!(result.sample_triangle_tests <= limits.max_sample_triangle_tests);
            assert!(result.ray_triangle_tests <= limits.max_ray_triangle_tests);
            assert!(result.topology_tests <= limits.max_topology_tests);
            assert!(result.shell_containment_tests <= limits.max_shell_containment_tests);
            let serialized = bytes(&result);
            assert!(serialized.len() <= MAX_SERIALIZED_BYTES);
            Outcome::Success(serialized)
        })
    })) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => Outcome::Refused(error.to_string()),
        Err(_) => panic!("bounded repeated campaign must never panic"),
    }
}

fn assert_refused_without_mutation(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanResultLimits,
) -> String {
    let before = (fingerprint(left), fingerprint(right));
    let first = outcome(left, right, operation, limits);
    let second = outcome(left, right, operation, limits);
    assert_eq!(first, second, "budget refusal must be replay-stable");
    assert!(matches!(first, Outcome::Refused(_)));
    assert_eq!(fingerprint(left), before.0);
    assert_eq!(fingerprint(right), before.1);
    match first {
        Outcome::Refused(error) => error,
        Outcome::Success(_) => unreachable!("explicitly restrictive budget accepted"),
    }
}

#[test]
fn repeated_bounded_cases_remain_deterministic_and_within_accounting_caps() {
    let mut rng = SplitMix64(SEED);
    let scales = [0.25_f32, 1.0, 16.0, 1_000.0];
    let mut accepted = 0;
    let mut refused = 0;
    for round in 0..ROUNDS {
        for case in 0..CASES_PER_ROUND {
            let seed = rng.next();
            let scale = scales[(round + case) % scales.len()];
            let left = tetrahedron(seed, scale, [0.0, 0.0, 0.0]);
            let separation = if (round + case) % 4 == 0 {
                5.0 * scale
            } else {
                0.25 * scale
            };
            let right = tetrahedron(
                seed ^ 0xfeed_face,
                scale,
                [separation, 0.125 * scale, -0.25 * scale],
            );
            let before = (fingerprint(&left), fingerprint(&right));
            let first = outcome(&left, &right, operation(round + case), limits());
            let second = outcome(&left, &right, operation(round + case), limits());
            assert_eq!(first, second);
            assert_eq!(fingerprint(&left), before.0);
            assert_eq!(fingerprint(&right), before.1);
            match first {
                Outcome::Success(serialized) => {
                    accepted += 1;
                    let decoded: GeneralBooleanResult =
                        serde_json::from_slice(&serialized).expect("result replay decodes");
                    assert!(decoded.complete);
                    assert!(decoded.propagated_error_checked);
                    assert!(!decoded.output_geometry_qualified);
                }
                Outcome::Refused(_) => refused += 1,
            }
        }
    }
    assert!(accepted > 0, "repeated campaign accepted no bounded cases");
    assert!(
        refused > 0,
        "repeated campaign exercised no conservative refusals"
    );
}

#[test]
fn restrictive_geometry_and_work_budgets_refuse_deterministically() {
    // Use the same side length as the reviewed crossing fixture and a
    // difference operation so the unconstrained path reaches construction.
    let left = tetrahedron(1, 1.0, [0.0, 0.0, 0.0]);
    let right = tetrahedron(1, 1.0, [0.35, 0.35, 0.35]);
    let mut variants = [limits(); 5];
    variants[0].max_geometry_bytes = 1;
    variants[1].max_output_vertices = 1;
    variants[2].max_output_triangles = 1;
    variants[3].max_topology_tests = 1;
    variants[4].max_sample_triangle_tests = 1;
    for variant in variants {
        let error = assert_refused_without_mutation(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            variant,
        );
        assert!(
            error.contains("limit") || error.contains("budget") || error.contains("positive"),
            "restrictive budget should explain refusal: {error}"
        );
    }
}

#[test]
fn cancellation_precedes_work_and_retry_remains_nonpublishing() {
    let left = tetrahedron(SEED, 1.0, [0.0, 0.0, 0.0]);
    let right = tetrahedron(SEED ^ 9, 1.0, [0.35, 0.35, 0.35]);
    let before = (fingerprint(&left), fingerprint(&right));
    let token = AtomicBool::new(true);
    for operation_index in 0..3 {
        let first = general_boolean_result_with_cancellation(
            &left,
            &right,
            operation(operation_index),
            limits(),
            &token,
        )
        .expect_err("pre-cancelled result must refuse");
        let second = general_boolean_result_with_cancellation(
            &left,
            &right,
            operation(operation_index),
            limits(),
            &token,
        )
        .expect_err("pre-cancelled retry must refuse");
        assert_eq!(first.to_string(), second.to_string());
        assert!(first.to_string().to_ascii_lowercase().contains("cancel"));
    }
    assert!(token.load(Ordering::Acquire));
    assert_eq!(fingerprint(&left), before.0);
    assert_eq!(fingerprint(&right), before.1);

    let not_cancelled = AtomicBool::new(false);
    let cancelled_retry = general_boolean_result_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        limits(),
        &not_cancelled,
    );
    match cancelled_retry {
        Ok(result) => {
            assert!(result.complete);
            assert!(result.propagated_error_checked);
            assert!(!result.output_geometry_qualified);
            assert!(result.geometry_bytes <= MAX_GEOMETRY_BYTES);
        }
        Err(error) => assert!(!error.to_string().contains("cancel")),
    }
    assert!(!not_cancelled.load(Ordering::Acquire));
}

#[test]
fn campaign_bounds_are_explicit_and_nonpublishing() {
    assert!(std::hint::black_box(ROUNDS * CASES_PER_ROUND) <= 64);
    assert!(std::hint::black_box(MAX_SERIALIZED_BYTES) <= 256 * 1024);
    assert!(std::hint::black_box(MAX_GEOMETRY_BYTES) <= 16 * 1024 * 1024);
}
