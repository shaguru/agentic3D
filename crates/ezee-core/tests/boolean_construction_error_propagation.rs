use ezee_core::{
    general_boolean_intersection_ledger, GeneralBooleanEventLimits, GeneralBooleanLimits, Mesh,
};
use serde_json::json;

fn tetra(name: &str, offset: [f32; 3]) -> Mesh {
    let positions = [
        [offset[0], offset[1], offset[2]],
        [2.0 + offset[0], offset[1], offset[2]],
        [offset[0], 2.0 + offset[1], offset[2]],
        [offset[0], offset[1], 2.0 + offset[2]],
    ];
    serde_json::from_value(json!({
        "name": name,
        "vertices": positions.into_iter().enumerate().map(|(index, position)| json!({
            "id": index + 1,
            "position": position,
        })).collect::<Vec<_>>(),
        "faces": [
            {"id": 5, "vertices": [1, 3, 2]},
            {"id": 6, "vertices": [1, 2, 4]},
            {"id": 7, "vertices": [1, 4, 3]},
            {"id": 8, "vertices": [2, 3, 4]},
        ],
        "uv0": {},
        "corner_normals": {},
        "next_component_id": 9,
    }))
    .unwrap()
}

#[test]
fn reused_events_publish_finite_monotonic_construction_intervals() {
    let left = tetra("left", [0.0, 0.0, 0.0]);
    let right = tetra("right", [0.35, 0.35, 0.35]);
    let ledger = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert!(ledger.complete);
    assert!(ledger.shared_event_reuses > 0);
    for event in &ledger.events {
        let [lower, upper] = event.construction_error_interval;
        assert_eq!(lower, 0.0);
        assert!(upper.is_finite());
        assert!(upper >= event.construction_error);
    }
}

#[test]
fn source_geometry_remains_unchanged_while_intervals_are_aggregated() {
    let left = tetra("left", [0.0, 0.0, 0.0]);
    let right = tetra("right", [0.35, 0.35, 0.35]);
    let left_before = serde_json::to_vec(&left).unwrap();
    let right_before = serde_json::to_vec(&right).unwrap();
    let _ = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .unwrap();
    assert_eq!(serde_json::to_vec(&left).unwrap(), left_before);
    assert_eq!(serde_json::to_vec(&right).unwrap(), right_before);
}
