//! Actual source-quad fan diagonal oracle for the G1 event boundary.
use ezee_core::{
    general_boolean_intersection_ledger, ComponentId, GeneralBooleanEventLimits,
    GeneralBooleanLimits, GeneralBooleanSupportKind, Mesh,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn fixture() -> (Mesh, Mesh) {
    let mut left = Mesh::cube("raw quad fan", 2.0).unwrap();
    left.uv0.insert(
        ComponentId(10),
        vec![[0.0, 0.0], [3.0, 0.0], [2.0, 4.0], [-1.0, 1.0]],
    );
    let positions = [
        [-0.625_f32, -0.5, 0.25],
        [0.75, -0.25, 1.75],
        [-0.375, 0.875, 1.625],
        [0.5, 0.625, 0.125],
    ];
    // This dyadic tetrahedron has negative determinant, so reverse the
    // standard positive-basis outward loops. All X/Y bounds lie inside the
    // cube. Only the top z=1 face cuts its interior, in a closed quadrilateral.
    let faces = [[1, 2, 3], [1, 4, 2], [1, 3, 4], [2, 4, 3]];
    let right: Mesh = serde_json::from_value(json!({
        "name":"oblique dyadic tetrahedron",
        "vertices":positions.iter().enumerate().map(|(i,p)| json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces":faces.iter().enumerate().map(|(i,ids)| json!({"id":i+5,"vertices":ids})).collect::<Vec<_>>(),
        "next_component_id":9
    })).unwrap();
    right.validate().unwrap();
    (left, right)
}

#[test]
fn persisted_quad_diagonal_reuses_events_and_retains_piecewise_affine_uvs() {
    let (left, right) = fixture();
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let ledger = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert_eq!(ledger.events.len(), 6);
    assert_eq!(ledger.segments.len(), 6);
    let mut diagonal_events = BTreeMap::<u32, BTreeSet<u32>>::new();
    let mut degree = BTreeMap::new();
    for segment in &ledger.segments {
        for endpoint in 0..2 {
            let id = segment.event_ids[endpoint];
            *degree.entry(id).or_insert(0_usize) += 1;
            let event = &ledger.events[id as usize];
            assert!((event.point[2] - 1.0).abs() < 1.0e-12);
            let support = segment.left_supports[endpoint];
            assert_eq!(support.source_face_id, ComponentId(10));
            let face = left.face(support.source_face_id).unwrap();
            let uv = &left.uv0[&face.id];
            let k = support.triangle_index as usize + 1;
            let corners = [0, k, k + 1];
            let bary = segment.left_barycentric[endpoint];
            let expected_uv = std::array::from_fn::<_, 2, _>(|axis| {
                (0..3)
                    .map(|corner| f64::from(uv[corners[corner]][axis]) * bary[corner])
                    .sum::<f64>()
            });
            let actual_uv = segment.left_uv0.unwrap()[endpoint];
            for axis in 0..2 {
                assert!((f64::from(actual_uv[axis]) - expected_uv[axis]).abs() < 2.0e-7);
            }
            let reconstructed = std::array::from_fn::<_, 3, _>(|axis| {
                (0..3)
                    .map(|corner| {
                        f64::from(
                            left.vertex(face.vertices[corners[corner]])
                                .unwrap()
                                .position[axis],
                        ) * bary[corner]
                    })
                    .sum::<f64>()
            });
            for (actual, expected) in reconstructed.into_iter().zip(event.point) {
                assert!((actual - expected).abs() < ledger.tolerance / 8.0);
            }
            if let GeneralBooleanSupportKind::Edge { from, to } = support.kind {
                if (from.min(to), from.max(to)) == (ComponentId(5), ComponentId(7)) {
                    assert!((event.point[0] - event.point[1]).abs() < 1.0e-12);
                    diagonal_events
                        .entry(id)
                        .or_default()
                        .insert(support.triangle_index);
                }
            }
        }
    }
    assert_eq!(diagonal_events.len(), 2);
    assert!(diagonal_events
        .values()
        .all(|fans| fans == &BTreeSet::from([0, 1])));
    assert_eq!(degree.len(), 6);
    assert!(degree.values().all(|degree| *degree == 2));
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}

#[test]
fn quad_fan_events_keep_identical_bytes_after_storage_reordering() {
    let (mut left, mut right) = fixture();
    let first = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    left.vertices.reverse();
    left.faces.reverse();
    right.vertices.reverse();
    right.faces.reverse();
    let replay = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&replay).unwrap()
    );
}
