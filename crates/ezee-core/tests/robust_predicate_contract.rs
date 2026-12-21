//! Independent dependency contract for the general Boolean source predicates.
//! Exact signs concern represented source coordinates, not constructed cuts.

use robust::{orient2d, orient3d, Coord, Coord3D};

fn point(v: [f32; 3]) -> Coord3D<f32> {
    Coord3D {
        x: v[0],
        y: v[1],
        z: v[2],
    }
}

fn integer_determinant(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> i128 {
    let [a, b, c] = [a, b, c].map(|v| v.map(i128::from));
    a[0] * (b[1] * c[2] - b[2] * c[1])
        + a[1] * (b[2] * c[0] - b[0] * c[2])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

#[test]
fn adaptive_orientation_retains_the_sign_lost_by_a_direct_f64_determinant() {
    // Integer row/column shears of a determinant-one matrix. Every coordinate
    // is represented exactly in f32, while the direct f64 sum cancels to zero.
    let a = [1_000_000_i64, 1_000_001, 1_000_000];
    let b = [0_i64, 1_000_000, 1];
    let c = [1_000_001_i64, 2_000_002, 1_000_002];
    assert_eq!(integer_determinant(a, b, c), 1);
    let [af, bf, cf] = [a, b, c].map(|v| v.map(|n| n as f64));
    let direct = af[0] * (bf[1] * cf[2] - bf[2] * cf[1])
        + af[1] * (bf[2] * cf[0] - bf[0] * cf[2])
        + af[2] * (bf[0] * cf[1] - bf[1] * cf[0]);
    assert_eq!(direct, 0.0);
    let [a, b, c] = [a, b, c].map(|v| point(v.map(|n| n as f32)));
    assert!(orient3d(a, b, c, point([0.0; 3])) > 0.0);
    assert!(orient3d(b, a, c, point([0.0; 3])) < 0.0);
}

#[test]
fn orientations_remain_finite_across_the_finite_f32_exponent_domain() {
    for scale in [f32::from_bits(1), f32::MIN_POSITIVE, 1.0, f32::MAX] {
        let a = point([scale, 0.0, 0.0]);
        let b = point([0.0, scale, 0.0]);
        let c = point([0.0, 0.0, scale]);
        let origin = point([0.0; 3]);
        let sign = orient3d(a, b, c, origin);
        assert!(sign.is_finite() && sign > 0.0, "scale {scale}");
        assert_eq!(orient3d(a, b, a, origin), 0.0);
        let projected = orient2d(
            Coord { x: scale, y: 0.0 },
            Coord { x: 0.0, y: scale },
            Coord { x: 0.0, y: 0.0 },
        );
        assert!(projected.is_finite() && projected > 0.0);
    }
}

#[test]
fn source_orientation_signs_match_an_independent_integer_oracle() {
    let mut state = 0x003d_2026_1104_u64;
    let mut coordinate = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((state >> 32) % 2_000_001) as i64 - 1_000_000
    };
    for _ in 0..2048 {
        let p: [[i64; 3]; 4] = std::array::from_fn(|_| std::array::from_fn(|_| coordinate()));
        let relative = [p[0], p[1], p[2]].map(|v| std::array::from_fn(|i| v[i] - p[3][i]));
        let exact = integer_determinant(relative[0], relative[1], relative[2]);
        let f = p.map(|v| point(v.map(|n| n as f32)));
        let actual = orient3d(f[0], f[1], f[2], f[3]);
        assert!(actual.is_finite());
        let sign = i128::from(actual > 0.0) - i128::from(actual < 0.0);
        assert_eq!(sign, exact.signum());
    }
}
