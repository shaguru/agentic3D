use ezee_core::{
    general_boolean_intersection_ledger, GeneralBooleanEventLimits, GeneralBooleanLimits,
    GeneralBooleanSupportKind, Mesh,
};
use serde_json::json;
use std::collections::BTreeSet;

fn tetra(name: &str, offset: [f32; 3], _turn: bool) -> Mesh {
    let positions = [
        [0.0 + offset[0], 0.0 + offset[1], 0.0 + offset[2]],
        [2.0 + offset[0], 0.0 + offset[1], 0.0 + offset[2]],
        [0.0 + offset[0], 2.0 + offset[1], 0.0 + offset[2]],
        [0.0 + offset[0], 0.0 + offset[1], 2.0 + offset[2]],
    ];
    let faces = vec![
        json!({"id":5,"vertices":[1,3,2]}),
        json!({"id":6,"vertices":[1,2,4]}),
        json!({"id":7,"vertices":[1,4,3]}),
        json!({"id":8,"vertices":[2,3,4]}),
    ];
    serde_json::from_value(json!({
        "name":name,
        "vertices":positions.into_iter().enumerate().map(|(index,position)| json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces":faces,
        "uv0":{},
        "corner_normals":{},
        "next_component_id":9
    })).unwrap()
}

fn options() -> (GeneralBooleanLimits, GeneralBooleanEventLimits) {
    (
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
}

#[test]
fn transverse_tetrahedra_emit_guarded_segments_and_barycentric_uv_provenance() {
    let left = tetra("left", [0.0, 0.0, 0.0], false);
    let right = tetra("right", [0.35, 0.35, 0.35], true);
    let (source_limits, event_limits) = options();
    let result =
        general_boolean_intersection_ledger(&left, &right, source_limits, event_limits).unwrap();
    assert!(result.complete);
    assert!(result.transverse_pairs > 0);
    assert_eq!(result.segments.len(), result.transverse_pairs);
    assert!(!result.events.is_empty());
    assert_eq!(result.event_participants, result.segments.len() * 4);
    for segment in &result.segments {
        assert_ne!(segment.event_ids[0], segment.event_ids[1]);
        for index in 0..2 {
            assert!((segment.event_ids[index] as usize) < result.events.len());
            let left_sum: f64 = segment.left_barycentric[index].into_iter().sum();
            let right_sum: f64 = segment.right_barycentric[index].into_iter().sum();
            assert!((left_sum - 1.0).abs() < 1e-9);
            assert!((right_sum - 1.0).abs() < 1e-9);
            assert!(segment.left_barycentric[index]
                .iter()
                .all(|value| *value >= -1e-8 && *value <= 1.0 + 1e-8));
            assert!(segment.right_barycentric[index]
                .iter()
                .all(|value| *value >= -1e-8 && *value <= 1.0 + 1e-8));
        }
    }
    let ids: BTreeSet<_> = result.events.iter().map(|event| event.id).collect();
    assert_eq!(ids.len(), result.events.len());
    assert!(result
        .events
        .iter()
        .all(|event| event.construction_error.is_finite()));
}

#[test]
fn event_output_is_deterministic_under_source_record_reordering_and_sparse_ids() {
    let left = tetra("left", [0.0, 0.0, 0.0], false);
    let right = tetra("right", [0.35, 0.35, 0.35], true);
    let (source_limits, event_limits) = options();
    let first =
        general_boolean_intersection_ledger(&left, &right, source_limits, event_limits).unwrap();
    let mut reordered_left = left.clone();
    reordered_left.vertices.reverse();
    reordered_left.faces.reverse();
    let mut reordered_right = right.clone();
    reordered_right.vertices.reverse();
    reordered_right.faces.reverse();
    let reordered = general_boolean_intersection_ledger(
        &reordered_left,
        &reordered_right,
        source_limits,
        event_limits,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&reordered).unwrap()
    );
    let mut left_value = serde_json::to_value(&left).unwrap();
    for vertex in left_value["vertices"].as_array_mut().unwrap() {
        vertex["id"] = (vertex["id"].as_u64().unwrap() * 31 + 101).into();
    }
    for face in left_value["faces"].as_array_mut().unwrap() {
        face["id"] = (face["id"].as_u64().unwrap() * 31 + 101).into();
        for id in face["vertices"].as_array_mut().unwrap() {
            *id = (id.as_u64().unwrap() * 31 + 101).into();
        }
    }
    left_value["next_component_id"] = (1000_u64).into();
    left_value["vertices"].as_array_mut().unwrap().reverse();
    left_value["faces"].as_array_mut().unwrap().reverse();
    let sparse: Mesh = serde_json::from_value(left_value).unwrap();
    let mut reordered = right.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    let second =
        general_boolean_intersection_ledger(&sparse, &reordered, source_limits, event_limits)
            .unwrap();
    assert_eq!(first.transverse_pairs, second.transverse_pairs);
    assert_eq!(first.events.len(), second.events.len());
    assert_eq!(first.segments.len(), second.segments.len());
    assert_ne!(first.source_triangle_digest, second.source_triangle_digest);
    assert_eq!(
        first
            .events
            .iter()
            .map(|event| event.point)
            .collect::<Vec<_>>(),
        second
            .events
            .iter()
            .map(|event| event.point)
            .collect::<Vec<_>>(),
    );
}

#[test]
fn unsupported_contacts_and_ledger_caps_reject_without_partial_events() {
    let left = tetra("left", [0.0, 0.0, 0.0], false);
    let identical = tetra("identical", [0.0, 0.0, 0.0], false);
    let (source_limits, event_limits) = options();
    let error = general_boolean_intersection_ledger(&left, &identical, source_limits, event_limits)
        .unwrap_err();
    assert!(error.to_string().contains("coplanar") || error.to_string().contains("tangent"));
    let right = tetra("right", [0.35, 0.35, 0.35], true);
    let mut limited = event_limits;
    limited.max_transverse_pairs = 1;
    let error =
        general_boolean_intersection_ledger(&left, &right, source_limits, limited).unwrap_err();
    assert!(error.to_string().contains("transverse-pair limit"));
    let mut close_limited = event_limits;
    close_limited.max_close_event_tests = 1;
    let error = general_boolean_intersection_ledger(&left, &right, source_limits, close_limited)
        .unwrap_err();
    assert!(error.to_string().contains("close-event"));
}

#[test]
fn support_keys_are_global_for_source_edges_and_preserve_fan_participants() {
    let left = tetra("left", [0.0, 0.0, 0.0], false);
    let right = tetra("right", [0.35, 0.35, 0.35], true);
    let (source_limits, event_limits) = options();
    let result =
        general_boolean_intersection_ledger(&left, &right, source_limits, event_limits).unwrap();
    assert!(result.shared_event_reuses > 0);
    for event in &result.events {
        for support in [event.left_support, event.right_support] {
            if let GeneralBooleanSupportKind::Edge { from, to } = support.kind {
                assert!(from < to);
            }
        }
    }
    let participant_faces = result
        .segments
        .iter()
        .flat_map(|segment| {
            segment
                .left_supports
                .iter()
                .map(|support| support.source_face_id)
        })
        .collect::<BTreeSet<_>>();
    assert!(!participant_faces.is_empty());
}

#[test]
fn source_uvs_are_interpolated_when_available_and_missing_uvs_stay_missing() {
    let mut left = tetra("left", [0.0, 0.0, 0.0], false);
    for face in &left.faces {
        left.uv0.insert(
            face.id,
            face.vertices
                .iter()
                .enumerate()
                .map(|(index, _)| [index as f32, index as f32 * 2.0])
                .collect(),
        );
    }
    let right = tetra("right", [0.35, 0.35, 0.35], true);
    let (source_limits, event_limits) = options();
    let result =
        general_boolean_intersection_ledger(&left, &right, source_limits, event_limits).unwrap();
    assert!(result
        .segments
        .iter()
        .any(|segment| segment.left_uv0.is_some()));
    assert!(result
        .segments
        .iter()
        .all(|segment| segment.right_uv0.is_none()));
}

#[test]
fn event_limits_accept_exact_budget_and_reject_one_below_without_partial_output() {
    let left = tetra("left", [0.0, 0.0, 0.0], false);
    let right = tetra("right", [0.35, 0.35, 0.35], true);
    let (source_limits, default_limits) = options();
    let baseline =
        general_boolean_intersection_ledger(&left, &right, source_limits, default_limits).unwrap();

    let mut exact_events = default_limits;
    exact_events.max_events = baseline.events.len();
    let exact =
        general_boolean_intersection_ledger(&left, &right, source_limits, exact_events).unwrap();
    assert_eq!(exact.events.len(), baseline.events.len());

    let mut below_events = default_limits;
    below_events.max_events = baseline.events.len().saturating_sub(1).max(1);
    let error = general_boolean_intersection_ledger(&left, &right, source_limits, below_events)
        .unwrap_err();
    assert!(error.to_string().contains("event limit"));

    let mut exact_participants = default_limits;
    exact_participants.max_event_participants = baseline.event_participants;
    let exact =
        general_boolean_intersection_ledger(&left, &right, source_limits, exact_participants)
            .unwrap();
    assert_eq!(exact.event_participants, baseline.event_participants);

    let mut below_participants = default_limits;
    below_participants.max_event_participants =
        baseline.event_participants.saturating_sub(1).max(1);
    let error =
        general_boolean_intersection_ledger(&left, &right, source_limits, below_participants)
            .unwrap_err();
    assert!(error.to_string().contains("event-participant limit"));
}

#[test]
fn unsupported_contact_errors_are_stable_and_class_specific() {
    let left = Mesh::cube("left", 2.0).unwrap();
    let (source_limits, event_limits) = options();

    let identical = Mesh::cube("identical", 2.0).unwrap();
    let coplanar =
        general_boolean_intersection_ledger(&left, &identical, source_limits, event_limits)
            .unwrap_err()
            .to_string();
    let coplanar_repeat =
        general_boolean_intersection_ledger(&left, &identical, source_limits, event_limits)
            .unwrap_err()
            .to_string();
    assert_eq!(coplanar, coplanar_repeat);
    assert_eq!(
        coplanar,
        "invalid argument: general Boolean event ledger rejects unsupported coplanar overlap"
    );

    let mut touching = Mesh::cube("touching", 2.0).unwrap();
    for vertex in &mut touching.vertices {
        vertex.position[0] += 2.0;
    }
    let tangent =
        general_boolean_intersection_ledger(&left, &touching, source_limits, event_limits)
            .unwrap_err()
            .to_string();
    let tangent_repeat =
        general_boolean_intersection_ledger(&left, &touching, source_limits, event_limits)
            .unwrap_err()
            .to_string();
    assert_eq!(tangent, tangent_repeat);
    assert_eq!(
        tangent,
        "invalid argument: general Boolean event ledger rejects tangent contact"
    );
}
