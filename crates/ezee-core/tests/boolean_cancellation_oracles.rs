//! Public cancellation refusal/retry controls with an analytic crossing fixture.

use ezee_core::{
    general_boolean_fragment_ledger_with_cancellation,
    general_boolean_intersection_ledger_with_cancellation, general_boolean_ledger, EzeeError,
    GeneralBooleanEventLimits, GeneralBooleanFragmentLimits, GeneralBooleanLimits,
    GeneralBooleanOperand, Mesh,
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};

fn tetrahedron(offset: f32) -> Mesh {
    let positions = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name": "public cancellation oracle tetrahedron",
        "vertices": positions.into_iter().enumerate()
            .map(|(index, position)| json!({"id":index+1,"position":position}))
            .collect::<Vec<_>>(),
        "faces": faces.into_iter().enumerate()
            .map(|(index, vertices)| json!({"id":index+5,"vertices":vertices,"material_slot":index}))
            .collect::<Vec<_>>(),
        "uv0": {}, "corner_normals": {}, "next_component_id": 9
    }))
    .unwrap()
}

#[test]
fn pre_cancel_refuses_before_invalid_limits_or_malformed_geometry() {
    let mut left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    left.faces[0].vertices.clear();
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let token = AtomicBool::new(true);
    let event_limits = GeneralBooleanEventLimits {
        max_events: 0,
        ..GeneralBooleanEventLimits::default()
    };
    let error = general_boolean_intersection_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        event_limits,
        &token,
    )
    .unwrap_err();
    assert!(matches!(error, EzeeError::InvalidArgument(_)));
    assert!(error.to_string().contains("during intersection.start"));
    let fragment_limits = GeneralBooleanFragmentLimits {
        max_fragments: 0,
        ..GeneralBooleanFragmentLimits::default()
    };
    let error = general_boolean_fragment_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        event_limits,
        fragment_limits,
        &token,
    )
    .unwrap_err();
    assert!(matches!(error, EzeeError::InvalidArgument(_)));
    assert!(error.to_string().contains("during fragments.start"));
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}

#[test]
fn cancelled_retry_preserves_analytic_event_loop_and_exact_identity_digests() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let token = AtomicBool::new(true);
    assert!(general_boolean_fragment_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        GeneralBooleanFragmentLimits::default(),
        &token,
    )
    .is_err());
    token.store(false, Ordering::Release);
    let events = general_boolean_intersection_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        &token,
    )
    .unwrap();
    let mut points = events
        .events
        .iter()
        .map(|event| event.point)
        .collect::<Vec<_>>();
    points.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then(a[1].total_cmp(&b[1]))
            .then(a[2].total_cmp(&b[2]))
    });
    let expected = [[0.25, 0.25, 1.5], [0.25, 1.5, 0.25], [1.5, 0.25, 0.25]];
    for (actual, expected) in points.into_iter().zip(expected) {
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!((actual - expected).abs() <= 2.0e-14);
        }
    }
    assert!(events.complete);
    assert_eq!(events.segments.len(), 3);
    let fragments = general_boolean_fragment_ledger_with_cancellation(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        GeneralBooleanFragmentLimits::default(),
        &token,
    )
    .unwrap();
    assert!(fragments.complete);
    assert_eq!(fragments.fragment_count, 20);
    let closed_loop = fragments
        .triangles
        .iter()
        .find(|triangle| {
            triangle.operand == GeneralBooleanOperand::Left && triangle.source_face_id.0 == 8
        })
        .unwrap();
    assert_eq!(closed_loop.fragments.len(), 7);
    assert!(closed_loop
        .fragments
        .iter()
        .any(|fragment| (fragment.normalized_area - 25.0 / 128.0).abs() < 1.0e-12));
    let source = general_boolean_ledger(&left, &right, GeneralBooleanLimits::default()).unwrap();
    let source_bytes =
        serde_json::to_vec(&(&source.left.triangles, &source.right.triangles)).unwrap();
    assert_eq!(
        fragments.source_triangle_digest,
        blake3::hash(&source_bytes).to_hex().to_string()
    );
    assert_eq!(
        fragments.event_ledger_digest,
        blake3::hash(&serde_json::to_vec(&events).unwrap())
            .to_hex()
            .to_string()
    );
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    assert!(!token.load(Ordering::Acquire));
}
