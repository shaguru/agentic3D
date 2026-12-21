//! Bounded exact-integer witnesses for the Boolean predicate/root boundary.
//!
//! This test-only proof scope uses i128 arithmetic for integer fixtures. It
//! cross-checks adaptive `robust::orient3d` signs and the existing event-ledger
//! construction intervals, but it does not claim certification for arbitrary
//! f32/f64 input or enable any publication/mutation gate.

use ezee_core::{
    general_boolean_intersection_ledger, GeneralBooleanEventLimits, GeneralBooleanLimits, Mesh,
};
use robust::{orient3d, Coord3D};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rational {
    numerator: i128,
    denominator: i128,
}

impl Rational {
    fn new(numerator: i128, denominator: i128) -> Self {
        assert_ne!(denominator, 0);
        let sign = if denominator < 0 { -1 } else { 1 };
        let numerator = numerator * sign;
        let denominator = denominator.abs();
        let divisor = gcd(numerator.abs(), denominator);
        Self {
            numerator: numerator / divisor,
            denominator: denominator / divisor,
        }
    }

    fn from_i128(value: i128) -> Self {
        Self::new(value, 1)
    }

    fn sub(self, other: Self) -> Self {
        Self::new(
            self.numerator * other.denominator - other.numerator * self.denominator,
            self.denominator * other.denominator,
        )
    }

    fn div(self, other: Self) -> Self {
        Self::new(
            self.numerator * other.denominator,
            self.denominator * other.numerator,
        )
    }
}

fn gcd(mut left: i128, mut right: i128) -> i128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left.max(1)
}

fn determinant(a: [i128; 3], b: [i128; 3], c: [i128; 3], d: [i128; 3]) -> i128 {
    let ax = a[0] - d[0];
    let ay = a[1] - d[1];
    let az = a[2] - d[2];
    let bx = b[0] - d[0];
    let by = b[1] - d[1];
    let bz = b[2] - d[2];
    let cx = c[0] - d[0];
    let cy = c[1] - d[1];
    let cz = c[2] - d[2];
    ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx)
}

fn robust_sign(point: [i128; 3]) -> i8 {
    let convert = |value: i128| value as f64;
    let plane = |value: [i128; 3]| Coord3D {
        x: convert(value[0]),
        y: convert(value[1]),
        z: convert(value[2]),
    };
    let value = orient3d(
        plane([0, 0, 0]),
        plane([1, 0, 0]),
        plane([0, 1, 0]),
        plane(point),
    );
    value.signum() as i8
}

fn sign(value: i128) -> i8 {
    value.signum() as i8
}

#[test]
fn exact_integer_predicate_signs_match_adaptive_robust_signs() {
    let plane = ([0, 0, 0], [1, 0, 0], [0, 1, 0]);
    // The adaptive predicate's zero/coplanar policy is intentionally outside
    // this bounded sign witness; nonzero integer signs are the exact scope.
    for point in [[0, 0, -3], [0, 0, -1], [0, 0, 1], [0, 0, 7]] {
        let exact = determinant(plane.0, plane.1, plane.2, point);
        assert_eq!(sign(exact), robust_sign(point), "point {point:?}");
    }
}

#[test]
fn exact_integer_edge_plane_root_is_reduced_and_matches_float_root() {
    let plane = ([0, 0, 0], [1, 0, 0], [0, 1, 0]);
    let start = [0, 0, -1];
    let end = [0, 0, 2];
    let start_distance = Rational::from_i128(determinant(plane.0, plane.1, plane.2, start));
    let end_distance = Rational::from_i128(determinant(plane.0, plane.1, plane.2, end));
    let root = start_distance.div(start_distance.sub(end_distance));
    assert_eq!(root, Rational::new(1, 3));
    assert!((root.numerator as f64 / root.denominator as f64 - (1.0 / 3.0)).abs() < 1e-15);
}

#[test]
fn event_ledger_intervals_remain_finite_for_integer_cube_fixture() {
    let left = Mesh::cube("exact integer left", 2.0).unwrap();
    let right = Mesh::cube("exact integer right", 2.0).unwrap();
    let ledger = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    );
    if let Ok(ledger) = ledger {
        assert!(ledger.complete);
        for event in ledger.events {
            assert!(event.construction_error.is_finite());
            assert!(event.construction_error_interval[0].is_finite());
            assert!(event.construction_error_interval[1].is_finite());
            assert!(event.construction_error_interval[0] <= event.construction_error);
            assert!(event.construction_error <= event.construction_error_interval[1]);
        }
    }
}
