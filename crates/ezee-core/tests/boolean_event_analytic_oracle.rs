//! Independent dyadic geometry oracle for the diagnostic event constructor.
//!
//! Tetrahedron A is x,y,z>=0, x+y+z<=2. Tetrahedron B is translated
//! by (1/4,1/4,1/4). Their surface crossing is exactly the three edges
//! of the triangle with vertices (3/2,1/4,1/4) and its permutations.
//! A common invertible dyadic affine map preserves those intersections and
//! gives an oracle whose source planes and crossing lines are not axis aligned.

use ezee_core::{
    general_boolean_intersection_ledger, ComponentId, GeneralBooleanEventLimits,
    GeneralBooleanLimits, GeneralBooleanOperand, GeneralBooleanSupportKind, Mesh,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn transformed(point: [f64; 3], oblique: bool) -> [f64; 3] {
    if !oblique {
        return point;
    }
    let [x, y, z] = point;
    [
        x + 0.25 * y + 0.5 * z + 7.25,
        0.5 * x + y + 0.25 * z - 3.5,
        0.25 * x + 0.5 * y + z + 2.125,
    ]
}

fn tetrahedron(offset: f64, oblique: bool, right: bool) -> Mesh {
    let base = [
        [offset, offset, offset],
        [2.0 + offset, offset, offset],
        [offset, 2.0 + offset, offset],
        [offset, offset, 2.0 + offset],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    let mut uv0 = BTreeMap::new();
    for (index, corners) in faces.iter().enumerate() {
        uv0.insert(
            (index + 5).to_string(),
            corners
                .iter()
                .map(|corner| {
                    let point = base[*corner - 1];
                    [point[0], point[if right { 2 } else { 1 }]]
                })
                .collect::<Vec<_>>(),
        );
    }
    let mesh: Mesh = serde_json::from_value(json!({
        "name": if right { "right-oracle" } else { "left-oracle" },
        "vertices": base.iter().enumerate().map(|(index, point)| json!({
            "id": index + 1, "position": transformed(*point, oblique)
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, corners)| json!({
            "id": index + 5, "vertices": corners, "material_slot": index
        })).collect::<Vec<_>>(),
        "uv0": uv0,
        "corner_normals": {},
        "next_component_id": 9
    }))
    .unwrap();
    mesh.validate().unwrap();
    mesh
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn assert_analytic_triangle(oblique: bool) {
    let left = tetrahedron(0.0, oblique, false);
    let right = tetrahedron(0.25, oblique, true);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let ledger = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert!(ledger.complete);
    assert_eq!(ledger.events.len(), 3);
    assert_eq!(ledger.segments.len(), 3);
    assert_eq!(ledger.transverse_pairs, 3);
    assert_eq!(ledger.shared_event_reuses, 3);
    assert_eq!(ledger.event_participants, 12);
    let expected = [[1.5, 0.25, 0.25], [0.25, 1.5, 0.25], [0.25, 0.25, 1.5]];
    let mut matched = BTreeSet::new();
    let mut base_by_id = BTreeMap::new();
    for event in &ledger.events {
        let (which, base) = expected
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                distance(event.point, transformed(**a, oblique))
                    .total_cmp(&distance(event.point, transformed(**b, oblique)))
            })
            .unwrap();
        assert!(
            matched.insert(which),
            "duplicate event at one analytic vertex"
        );
        let residual = distance(event.point, transformed(*base, oblique));
        assert!(
            residual < 1.0e-10,
            "nonanalytic event point: {:?}",
            event.point
        );
        assert!(event.construction_error.is_finite());
        assert!(event.construction_error <= ledger.tolerance / 8.0);
        assert!(residual <= event.construction_error * 1.01 + 1.0e-14);
        assert_eq!(event.left_support.operand, GeneralBooleanOperand::Left);
        assert_eq!(event.left_support.source_face_id, ComponentId(8));
        assert_eq!(
            event.left_support.kind,
            GeneralBooleanSupportKind::TriangleInterior
        );
        let GeneralBooleanSupportKind::Edge { from, to } = event.right_support.kind else {
            panic!("analytic endpoint must lie on a right source edge");
        };
        assert_eq!(from.min(to), ComponentId(1));
        assert_eq!(from.max(to), ComponentId(which as u64 + 2));
        base_by_id.insert(event.id, *base);
    }
    assert_eq!(matched.len(), 3);
    let mut degree = BTreeMap::new();
    let mut edges = BTreeSet::new();
    for segment in &ledger.segments {
        let [a, b] = segment.event_ids;
        assert_ne!(a, b);
        assert!(
            edges.insert((a.min(b), a.max(b))),
            "duplicate analytic segment"
        );
        *degree.entry(a).or_insert(0) += 1;
        *degree.entry(b).or_insert(0) += 1;
        for (endpoint, id) in segment.event_ids.iter().enumerate() {
            let base = base_by_id[id];
            // A's diagonal face uses original corners 2,3,4; its exact
            // barycentrics are simply the pre-transform coordinates / 2.
            for (actual, expected) in segment.left_barycentric[endpoint]
                .iter()
                .zip(base.map(|coordinate| coordinate / 2.0))
            {
                assert!((actual - expected).abs() < 1.0e-10);
            }
            let left_uv = segment.left_uv0.unwrap()[endpoint];
            let right_uv = segment.right_uv0.unwrap()[endpoint];
            assert!((f64::from(left_uv[0]) - base[0]).abs() < 1.0e-7);
            assert!((f64::from(left_uv[1]) - base[1]).abs() < 1.0e-7);
            assert!((f64::from(right_uv[0]) - base[0]).abs() < 1.0e-7);
            assert!((f64::from(right_uv[1]) - base[2]).abs() < 1.0e-7);
        }
    }
    assert_eq!(degree.len(), 3);
    assert!(degree.values().all(|count| *count == 2));
    assert_eq!(serde_json::to_vec(&left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(&right).unwrap(), before.1);
    let mut reordered_left = left;
    let mut reordered_right = right;
    reordered_left.vertices.reverse();
    reordered_left.faces.reverse();
    reordered_right.vertices.reverse();
    reordered_right.faces.reverse();
    let replay = general_boolean_intersection_ledger(
        &reordered_left,
        &reordered_right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_vec(&replay).unwrap(),
        serde_json::to_vec(&ledger).unwrap()
    );
}

#[test]
fn analytic_translated_tetrahedra_have_exact_triangle_crossing() {
    assert_analytic_triangle(false);
}

#[test]
fn analytic_oblique_affine_tetrahedra_have_the_transformed_crossing() {
    assert_analytic_triangle(true);
}
