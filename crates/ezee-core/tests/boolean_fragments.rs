use ezee_core::{
    general_boolean_fragment_ledger, GeneralBooleanEventLimits,
    GeneralBooleanFragmentConstraintKind, GeneralBooleanFragmentLedger,
    GeneralBooleanFragmentLimits, GeneralBooleanFragmentVertexKind, GeneralBooleanLimits,
    GeneralBooleanOperand, Mesh,
};
use serde_json::json;
use std::collections::BTreeMap;

fn tetrahedron(offset: f32) -> Mesh {
    let base = [
        [offset, offset, offset],
        [2.0 + offset, offset, offset],
        [offset, 2.0 + offset, offset],
        [offset, offset, 2.0 + offset],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name":"fragment-tetrahedron",
        "vertices":base.into_iter().enumerate().map(|(index,position)| json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces":faces.into_iter().enumerate().map(|(index,vertices)| json!({"id":index+5,"vertices":vertices,"material_slot":index})).collect::<Vec<_>>(),
        "uv0":{},"corner_normals":{},"next_component_id":9
    })).unwrap()
}

fn fragments(
    left: &Mesh,
    right: &Mesh,
    limits: GeneralBooleanFragmentLimits,
) -> GeneralBooleanFragmentLedger {
    general_boolean_fragment_ledger(
        left,
        right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        limits,
    )
    .unwrap()
}

#[test]
fn transverse_triangle_chords_and_closed_internal_loop_cover_every_source_triangle() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let result = fragments(&left, &right, GeneralBooleanFragmentLimits::default());
    assert!(result.complete);
    assert_eq!(result.triangles.len(), 8);
    assert_eq!(result.fragment_count, 20);
    let loop_triangle = result
        .triangles
        .iter()
        .find(|triangle| {
            triangle.operand == GeneralBooleanOperand::Left && triangle.source_face_id.0 == 8
        })
        .unwrap();
    assert_eq!(loop_triangle.vertices.len(), 6);
    assert_eq!(loop_triangle.fragments.len(), 7);
    assert_eq!(
        loop_triangle
            .constraints
            .iter()
            .filter(|constraint| matches!(
                constraint.kind,
                GeneralBooleanFragmentConstraintKind::Intersection { .. }
            ))
            .count(),
        3
    );
    let inner = loop_triangle
        .fragments
        .iter()
        .filter(|fragment| {
            fragment.vertices.iter().all(|index| {
                matches!(
                    loop_triangle.vertices[*index as usize].kind,
                    GeneralBooleanFragmentVertexKind::Event(_)
                )
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        inner.len(),
        1,
        "the closed cut loop's interior must remain until G3 classification"
    );
    assert!((inner[0].normalized_area - 25.0 / 128.0).abs() < 1.0e-12);
    assert_eq!(
        result
            .triangles
            .iter()
            .filter(|triangle| triangle.operand == GeneralBooleanOperand::Right
                && triangle.source_face_id.0 != 8
                && triangle.fragments.len() == 3)
            .count(),
        3
    );
    for triangle in &result.triangles {
        assert!((triangle.normalized_area_sum - 0.5).abs() < 1.0e-12);
        assert!(triangle
            .fragments
            .iter()
            .all(|fragment| fragment.normalized_area > 0.0));
        assert!(triangle.frame.max_combined_event_error <= result.tolerance * 0.125);
    }
    assert_eq!(
        before,
        (
            serde_json::to_vec(&left).unwrap(),
            serde_json::to_vec(&right).unwrap()
        )
    );
}

#[test]
fn shared_edge_events_keep_one_identity_in_every_incident_triangle() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.35);
    let result = fragments(&left, &right, GeneralBooleanFragmentLimits::default());
    let mut participants: BTreeMap<u32, Vec<[f64; 3]>> = BTreeMap::new();
    for triangle in result
        .triangles
        .iter()
        .filter(|triangle| triangle.operand == GeneralBooleanOperand::Right)
    {
        for vertex in &triangle.vertices {
            if let GeneralBooleanFragmentVertexKind::Event(id) = vertex.kind {
                participants.entry(id).or_default().push(vertex.point);
                assert!(vertex.barycentric.contains(&0.0));
            }
        }
    }
    assert_eq!(participants.len(), 3);
    for points in participants.values() {
        assert_eq!(points.len(), 2);
        assert!(points.iter().all(|point| *point == points[0]));
    }
}

#[test]
fn output_is_byte_deterministic_under_record_reordering_and_sparse_ids() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let limits = GeneralBooleanFragmentLimits::default();
    let first = fragments(&left, &right, limits);
    let mut reordered_left = left.clone();
    let mut reordered_right = right.clone();
    reordered_left.vertices.reverse();
    reordered_left.faces.reverse();
    reordered_right.vertices.reverse();
    reordered_right.faces.reverse();
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&fragments(&reordered_left, &reordered_right, limits)).unwrap()
    );
    let mut sparse_value = serde_json::to_value(&left).unwrap();
    for vertex in sparse_value["vertices"].as_array_mut().unwrap() {
        vertex["id"] = (vertex["id"].as_u64().unwrap() * 31 + 101).into();
    }
    for face in sparse_value["faces"].as_array_mut().unwrap() {
        face["id"] = (face["id"].as_u64().unwrap() * 31 + 101).into();
        for id in face["vertices"].as_array_mut().unwrap() {
            *id = (id.as_u64().unwrap() * 31 + 101).into();
        }
    }
    sparse_value["next_component_id"] = 1000.into();
    let sparse: Mesh = serde_json::from_value(sparse_value).unwrap();
    let result = fragments(&sparse, &right, limits);
    assert_ne!(first.source_triangle_digest, result.source_triangle_digest);
    assert_eq!(first.fragment_count, result.fragment_count);
    assert_eq!(first.vertex_count, result.vertex_count);
    assert_eq!(first.constraint_count, result.constraint_count);
}

#[test]
fn fragment_vertices_preserve_per_face_uv_and_material_provenance() {
    let mut left = tetrahedron(0.0);
    for face in &left.faces {
        left.uv0
            .insert(face.id, vec![[0.0, 1.0], [2.0, 3.0], [4.0, 5.0]]);
    }
    let right = tetrahedron(0.25);
    let result = fragments(&left, &right, GeneralBooleanFragmentLimits::default());
    for triangle in &result.triangles {
        let source = if triangle.operand == GeneralBooleanOperand::Left {
            &left
        } else {
            &right
        };
        let face = source.face(triangle.source_face_id).unwrap();
        assert_eq!(triangle.material_slot, face.material_slot);
        for vertex in &triangle.vertices {
            if triangle.operand == GeneralBooleanOperand::Right {
                assert_eq!(vertex.uv0, None);
                continue;
            }
            let expected = [
                2.0 * vertex.barycentric[1] + 4.0 * vertex.barycentric[2],
                vertex.barycentric[0] + 3.0 * vertex.barycentric[1] + 5.0 * vertex.barycentric[2],
            ];
            let actual = vertex.uv0.unwrap();
            for axis in 0..2 {
                assert!((actual[axis] as f64 - expected[axis]).abs() < 1.0e-6);
            }
        }
    }
}

#[test]
fn every_fragment_budget_accepts_exact_count_and_rejects_one_below_atomically() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let baseline = fragments(&left, &right, GeneralBooleanFragmentLimits::default());
    type Setter = fn(&mut GeneralBooleanFragmentLimits, usize);
    let checks: [(usize, Setter, &str); 5] = [
        (
            baseline.vertex_count,
            |limits, value| limits.max_vertices = value,
            "vertex limit",
        ),
        (
            baseline.constraint_count,
            |limits, value| limits.max_constraints = value,
            "constraint limit",
        ),
        (
            baseline.fragment_count,
            |limits, value| limits.max_fragments = value,
            "count limit",
        ),
        (
            baseline.planar_tests,
            |limits, value| limits.max_planar_tests = value,
            "planar-test limit",
        ),
        (
            baseline.geometry_bytes,
            |limits, value| limits.max_geometry_bytes = value,
            "geometry-byte limit",
        ),
    ];
    for (count, set, label) in checks {
        assert!(count > 1);
        let mut exact = GeneralBooleanFragmentLimits::default();
        set(&mut exact, count);
        assert_eq!(fragments(&left, &right, exact), baseline);
        let mut below = GeneralBooleanFragmentLimits::default();
        set(&mut below, count - 1);
        let error = general_boolean_fragment_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            below,
        )
        .unwrap_err();
        assert!(
            error.to_string().contains(label),
            "unexpected {label}: {error}"
        );
        assert_eq!(
            before,
            (
                serde_json::to_vec(&left).unwrap(),
                serde_json::to_vec(&right).unwrap()
            )
        );
    }
}

#[test]
fn serialized_diagnostics_never_authorize_construction_and_contacts_reject() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let limits = GeneralBooleanFragmentLimits::default();
    let baseline = fragments(&left, &right, limits);
    let mut serialized = serde_json::to_value(&baseline).unwrap();
    serialized["complete"] = false.into();
    serialized["triangles"][0]["vertices"][0]["point"][0] = 999.0.into();
    let altered: GeneralBooleanFragmentLedger = serde_json::from_value(serialized).unwrap();
    assert_ne!(baseline, altered);
    assert_eq!(baseline, fragments(&left, &right, limits));
    let before = serde_json::to_vec(&left).unwrap();
    let error = general_boolean_fragment_ledger(
        &left,
        &left,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        limits,
    )
    .unwrap_err();
    assert!(error.to_string().contains("coplanar") || error.to_string().contains("tangent"));
    assert_eq!(before, serde_json::to_vec(&left).unwrap());
}
