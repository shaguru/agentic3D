//! Independent G2 fragment/constraint oracles.
//!
//! These tests do not call a production fragment or constrained-triangulation
//! API. They validate analytic fixtures and invariants independently of the
//! implementation. A passing oracle test does not qualify a production ledger
//! or prove that a production Boolean mesh exists.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct P2 {
    x: i64,
    y: i64,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct P3 {
    x: i64,
    y: i64,
    z: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Fragment {
    corners: [P2; 3],
    source_face: u64,
    source_triangle: u32,
    source_corner_ids: [u64; 3],
}

fn orient(a: P2, b: P2, c: P2) -> i128 {
    i128::from(b.x - a.x) * i128::from(c.y - a.y) - i128::from(b.y - a.y) * i128::from(c.x - a.x)
}

fn polygon_area2(points: &[P2]) -> i128 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
        .map(|(a, b)| i128::from(a.x) * i128::from(b.y) - i128::from(a.y) * i128::from(b.x))
        .sum::<i128>()
        .abs()
}

fn edge_key(a: P2, b: P2) -> (P2, P2) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn fragment_edges(fragment: &Fragment) -> [(P2, P2); 3] {
    [
        edge_key(fragment.corners[0], fragment.corners[1]),
        edge_key(fragment.corners[1], fragment.corners[2]),
        edge_key(fragment.corners[2], fragment.corners[0]),
    ]
}

fn canonical_triangle_corners(mut corners: [P2; 3]) -> [P2; 3] {
    corners.sort();
    corners
}

fn strictly_inside_segment(point: P2, a: P2, b: P2) -> bool {
    point != a
        && point != b
        && orient(a, b, point) == 0
        && point.x >= a.x.min(b.x)
        && point.x <= a.x.max(b.x)
        && point.y >= a.y.min(b.y)
        && point.y <= a.y.max(b.y)
}

fn positive_area_overlap(a: [P2; 3], b: [P2; 3]) -> bool {
    // Exact separating-axis theorem for two nondegenerate convex triangles.
    // Touching at an edge/vertex is a separation and therefore not overlap.
    for triangle in [a, b] {
        for index in 0..3 {
            let p = triangle[index];
            let q = triangle[(index + 1) % 3];
            let nx = -i128::from(q.y - p.y);
            let ny = i128::from(q.x - p.x);
            let project = |r: P2| nx * i128::from(r.x) + ny * i128::from(r.y);
            let pa = a.map(project);
            let pb = b.map(project);
            let (amin, amax) = (*pa.iter().min().unwrap(), *pa.iter().max().unwrap());
            let (bmin, bmax) = (*pb.iter().min().unwrap(), *pb.iter().max().unwrap());
            if amax <= bmin || bmax <= amin {
                return false;
            }
        }
    }
    true
}

fn segment_chain_covers(required: (P2, P2), edges: &[(P2, P2)]) -> bool {
    let (a, b) = required;
    if a == b {
        return true;
    }
    let use_x = (b.x - a.x).abs() >= (b.y - a.y).abs();
    let target = if use_x {
        (a.x.min(b.x), a.x.max(b.x))
    } else {
        (a.y.min(b.y), a.y.max(b.y))
    };
    let mut intervals = edges
        .iter()
        .filter_map(|&(u, v)| {
            if orient(a, b, u) != 0 || orient(a, b, v) != 0 {
                return None;
            }
            let interval = if use_x {
                (u.x.min(v.x), u.x.max(v.x))
            } else {
                (u.y.min(v.y), u.y.max(v.y))
            };
            if interval.1 < target.0 || interval.0 > target.1 {
                None
            } else {
                Some(interval)
            }
        })
        .collect::<Vec<_>>();
    intervals.sort_unstable();
    let mut covered = target.0;
    for (lo, hi) in intervals {
        if hi < covered {
            continue;
        }
        if lo > covered {
            return false;
        }
        covered = covered.max(hi);
        if covered >= target.1 {
            return true;
        }
    }
    false
}

fn quad_fragments(
    [a, b, c, d]: [P2; 4],
    source_face: u64,
    source_corner_ids: [u64; 3],
) -> [Fragment; 2] {
    [
        Fragment {
            corners: [a, b, c],
            source_face,
            source_triangle: 0,
            source_corner_ids,
        },
        Fragment {
            corners: [a, c, d],
            source_face,
            source_triangle: 0,
            source_corner_ids,
        },
    ]
}

fn assert_fragment_contract(
    fragments: &[Fragment],
    expected_area2: i128,
    required_constraints: &BTreeSet<(P2, P2)>,
) {
    assert!(!fragments.is_empty());
    let mut edge_counts = BTreeMap::<(P2, P2), usize>::new();
    let mut provenance = BTreeSet::new();
    let all_edges = fragments
        .iter()
        .flat_map(fragment_edges)
        .collect::<Vec<_>>();
    let mut area_sum = 0_i128;
    for fragment in fragments {
        let area = orient(
            fragment.corners[0],
            fragment.corners[1],
            fragment.corners[2],
        );
        assert!(area > 0, "zero-area or reversed fragment: {fragment:?}");
        area_sum += area;
        assert!(
            provenance.insert((
                fragment.source_face,
                fragment.source_triangle,
                fragment.source_corner_ids,
                canonical_triangle_corners(fragment.corners)
            )),
            "duplicate fragment provenance and geometry"
        );
        for edge in fragment_edges(fragment) {
            *edge_counts.entry(edge).or_default() += 1;
        }
    }
    assert_eq!(area_sum, expected_area2, "coverage area differs");
    for (index, fragment) in fragments.iter().enumerate() {
        for other in &fragments[index + 1..] {
            assert!(
                !positive_area_overlap(fragment.corners, other.corners),
                "positive-area overlap"
            );
        }
        for point in fragment.corners {
            assert!(
                all_edges
                    .iter()
                    .all(|&(a, b)| !strictly_inside_segment(point, a, b)),
                "T-junction at {point:?}"
            );
        }
    }
    for constraint in required_constraints {
        assert!(
            segment_chain_covers(*constraint, &all_edges),
            "missing constraint coverage {constraint:?}"
        );
    }
    // A valid closed planar arrangement has each internal edge twice and each
    // outer/hole boundary edge once. No edge may be used more than twice.
    assert!(edge_counts.values().all(|count| *count <= 2));
}

fn assert_boundary_incidence(fragments: &[Fragment], boundary: &BTreeSet<(P2, P2)>) {
    let mut counts = BTreeMap::<(P2, P2), usize>::new();
    for edge in fragments.iter().flat_map(fragment_edges) {
        *counts.entry(edge).or_default() += 1;
    }
    assert!(boundary.iter().all(|edge| counts.get(edge) == Some(&1)));
    for (edge, count) in counts {
        assert_eq!(count, if boundary.contains(&edge) { 1 } else { 2 });
    }
}

type FragmentKey = (u64, u32, [u64; 3], [P2; 3]);

fn canonical_fragment_order(fragments: &[Fragment]) -> Vec<FragmentKey> {
    let mut keys = fragments
        .iter()
        .map(|fragment| {
            (
                fragment.source_face,
                fragment.source_triangle,
                fragment.source_corner_ids,
                canonical_triangle_corners(fragment.corners),
            )
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys
}

fn cross3(a: P3, b: P3) -> P3 {
    P3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

fn sub3(a: P3, b: P3) -> P3 {
    P3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

fn dot3(a: P3, b: P3) -> i128 {
    i128::from(a.x) * i128::from(b.x)
        + i128::from(a.y) * i128::from(b.y)
        + i128::from(a.z) * i128::from(b.z)
}

fn signed_tetra_volume6(a: P3, b: P3, c: P3, d: P3) -> i128 {
    dot3(sub3(b, a), cross3(sub3(c, a), sub3(d, a)))
}

#[test]
fn oblique_dyadic_tetrahedron_has_exact_independent_volume_and_provenance() {
    // This is an oblique integer (hence dyadic) tetrahedron. The determinant
    // is independent of any f64 construction or triangulation implementation.
    let a = P3 { x: 0, y: 0, z: 0 };
    let b = P3 { x: 4, y: 0, z: 0 };
    let c = P3 { x: 1, y: 4, z: 0 };
    let d = P3 { x: 0, y: 1, z: 4 };
    let expected_volume6 = signed_tetra_volume6(a, b, c, d);
    assert_eq!(expected_volume6, 64);

    // Outward-oriented boundary triangles. Every triangle carries the source
    // face and source corner IDs a future fragment must preserve.
    let surface = [
        (1_u64, 0_u32, [1, 3, 2], [a, c, b]),
        (2, 0, [1, 2, 4], [a, b, d]),
        (3, 0, [1, 4, 3], [a, d, c]),
        (4, 0, [2, 3, 4], [b, c, d]),
    ];
    let measured = surface
        .iter()
        .map(|(_, _, _, [p, q, r])| signed_tetra_volume6(a, *p, *q, *r))
        .sum::<i128>();
    assert_eq!(measured, expected_volume6);
    let mut ids = BTreeSet::new();
    for (face, triangle, corners, _) in surface {
        assert!(ids.insert((face, triangle, corners)));
    }
    assert_eq!(ids.len(), 4);
}

#[test]
fn persisted_quad_fan_diagonal_is_a_required_constraint_with_stable_provenance() {
    let a = P2 { x: 0, y: 0 };
    let b = P2 { x: 4, y: 0 };
    let c = P2 { x: 4, y: 4 };
    let d = P2 { x: 0, y: 4 };
    let fragments = vec![
        Fragment {
            corners: [a, b, c],
            source_face: 91,
            source_triangle: 0,
            source_corner_ids: [10, 11, 12],
        },
        Fragment {
            corners: [a, c, d],
            source_face: 91,
            source_triangle: 1,
            source_corner_ids: [10, 12, 13],
        },
    ];
    let constraints = [
        edge_key(a, b),
        edge_key(b, c),
        edge_key(c, d),
        edge_key(d, a),
        edge_key(a, c),
    ]
    .into_iter()
    .collect();
    assert_fragment_contract(&fragments, 32, &constraints);
    assert_boundary_incidence(
        &fragments,
        &[
            edge_key(a, b),
            edge_key(b, c),
            edge_key(c, d),
            edge_key(d, a),
        ]
        .into_iter()
        .collect(),
    );
    let mut reordered = fragments.clone();
    reordered.reverse();
    assert_eq!(
        canonical_fragment_order(&fragments),
        canonical_fragment_order(&reordered)
    );
    assert!(canonical_fragment_order(&fragments).contains(&(
        91,
        0,
        [10, 11, 12],
        canonical_triangle_corners([a, b, c])
    )));
    assert!(canonical_fragment_order(&fragments).contains(&(
        91,
        1,
        [10, 12, 13],
        canonical_triangle_corners([a, c, d])
    )));
}

#[test]
fn closed_internal_cut_loop_has_complete_nonoverlapping_oracle_fragments() {
    // An outer 8x8 square with a 4x4 closed internal loop. Four trapezoids
    // connect corresponding outer/inner corners without any T-junctions.
    let outer_points = [
        P2 { x: 0, y: 0 },
        P2 { x: 8, y: 0 },
        P2 { x: 8, y: 8 },
        P2 { x: 0, y: 8 },
    ];
    let inner_points = [
        P2 { x: 2, y: 2 },
        P2 { x: 6, y: 2 },
        P2 { x: 6, y: 6 },
        P2 { x: 2, y: 6 },
    ];
    let mut fragments = Vec::new();
    for side in 0..4 {
        let next = (side + 1) % 4;
        fragments.extend(quad_fragments(
            [
                outer_points[side],
                outer_points[next],
                inner_points[next],
                inner_points[side],
            ],
            10 + side as u64,
            [1, 2, 3],
        ));
    }
    let outer = [
        edge_key(P2 { x: 0, y: 0 }, P2 { x: 8, y: 0 }),
        edge_key(P2 { x: 8, y: 0 }, P2 { x: 8, y: 8 }),
        edge_key(P2 { x: 8, y: 8 }, P2 { x: 0, y: 8 }),
        edge_key(P2 { x: 0, y: 8 }, P2 { x: 0, y: 0 }),
    ];
    let hole = [
        edge_key(P2 { x: 2, y: 2 }, P2 { x: 6, y: 2 }),
        edge_key(P2 { x: 6, y: 2 }, P2 { x: 6, y: 6 }),
        edge_key(P2 { x: 6, y: 6 }, P2 { x: 2, y: 6 }),
        edge_key(P2 { x: 2, y: 6 }, P2 { x: 2, y: 2 }),
    ];
    let constraints = outer.into_iter().chain(hole).collect();
    assert_fragment_contract(&fragments, 2 * (64 - 16), &constraints);
    assert_boundary_incidence(&fragments, &constraints);
    let hole_triangles = [
        [inner_points[0], inner_points[1], inner_points[2]],
        [inner_points[0], inner_points[2], inner_points[3]],
    ];
    for fragment in &fragments {
        assert!(fragment
            .corners
            .iter()
            .all(|point| (0..=8).contains(&point.x) && (0..=8).contains(&point.y)));
        assert!(hole_triangles
            .iter()
            .all(|&hole| !positive_area_overlap(fragment.corners, hole)));
    }
    assert_eq!(fragments.len(), 8);
    assert_eq!(
        polygon_area2(&[
            P2 { x: 0, y: 0 },
            P2 { x: 8, y: 0 },
            P2 { x: 8, y: 8 },
            P2 { x: 0, y: 8 }
        ]),
        128
    );
    assert_eq!(
        polygon_area2(&[
            P2 { x: 2, y: 2 },
            P2 { x: 6, y: 2 },
            P2 { x: 6, y: 6 },
            P2 { x: 2, y: 6 }
        ]),
        32
    );
}

#[test]
fn oracle_rejects_missing_constraint_and_duplicate_geometry_with_provenance() {
    let a = P2 { x: 0, y: 0 };
    let b = P2 { x: 2, y: 0 };
    let c = P2 { x: 2, y: 2 };
    let d = P2 { x: 0, y: 2 };
    let fragments = vec![
        Fragment {
            corners: [a, b, c],
            source_face: 1,
            source_triangle: 0,
            source_corner_ids: [1, 2, 3],
        },
        Fragment {
            corners: [a, c, d],
            source_face: 1,
            source_triangle: 0,
            source_corner_ids: [1, 2, 3],
        },
    ];
    let constraints = [
        edge_key(a, b),
        edge_key(b, c),
        edge_key(c, d),
        edge_key(d, a),
        edge_key(a, c),
    ]
    .into_iter()
    .collect();
    // Several different fragments may share source provenance.
    assert_fragment_contract(&fragments, 8, &constraints);
    let mut duplicate = fragments.clone();
    duplicate.push(fragments[0]);
    let result =
        std::panic::catch_unwind(|| assert_fragment_contract(&duplicate, 12, &constraints));
    assert!(
        result.is_err(),
        "duplicate geometry and provenance must fail the oracle"
    );
    let mut missing = constraints.clone();
    missing.insert(edge_key(b, d));
    let result = std::panic::catch_unwind(|| assert_fragment_contract(&fragments, 8, &missing));
    assert!(
        result.is_err(),
        "unrepresented crossing diagonal must fail the oracle"
    );
}

#[test]
fn oracle_rejects_overlap_even_when_total_area_matches() {
    let a = P2 { x: 0, y: 0 };
    let b = P2 { x: 4, y: 0 };
    let c = P2 { x: 4, y: 4 };
    let fragment = Fragment {
        corners: [a, b, c],
        source_face: 1,
        source_triangle: 0,
        source_corner_ids: [1, 2, 3],
    };
    let mut other = fragment;
    other.source_face = 2;
    let result = std::panic::catch_unwind(|| {
        assert_fragment_contract(&[fragment, other], 32, &BTreeSet::new());
    });
    assert!(
        result.is_err(),
        "matching area alone must not admit overlap"
    );
}

#[test]
fn oracle_rejects_t_junction_in_an_otherwise_complete_square() {
    let a = P2 { x: 0, y: 0 };
    let b = P2 { x: 4, y: 0 };
    let c = P2 { x: 4, y: 4 };
    let d = P2 { x: 0, y: 4 };
    let mid = P2 { x: 2, y: 2 };
    let fragments = [[a, b, mid], [b, c, mid], [a, c, d]].map(|corners| Fragment {
        corners,
        source_face: 1,
        source_triangle: 0,
        source_corner_ids: [1, 2, 3],
    });
    let constraints = [
        edge_key(a, b),
        edge_key(b, c),
        edge_key(c, d),
        edge_key(d, a),
    ]
    .into_iter()
    .collect();
    let result =
        std::panic::catch_unwind(|| assert_fragment_contract(&fragments, 32, &constraints));
    assert!(result.is_err(), "unsplit shared edge must fail the oracle");
}

#[test]
fn collinear_constraint_chain_must_cover_every_interval() {
    let p = |x| P2 { x, y: 0 };
    assert!(segment_chain_covers(
        (p(0), p(8)),
        &[(p(0), p(2)), (p(2), p(6)), (p(6), p(8))]
    ));
    assert!(segment_chain_covers(
        (p(8), p(0)),
        &[(p(8), p(6)), (p(6), p(2)), (p(2), p(0))]
    ));
    assert!(!segment_chain_covers(
        (p(0), p(8)),
        &[(p(0), p(2)), (p(3), p(8))]
    ));
}
