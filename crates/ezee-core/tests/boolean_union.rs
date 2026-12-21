use ezee_core::{boolean_union_disjoint, Mesh};
use std::collections::BTreeSet;

fn cube(name: &str) -> Mesh {
    Mesh::cube(name, 2.0).unwrap()
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

fn positions(mesh: &Mesh) -> Vec<[u32; 3]> {
    let mut positions: Vec<_> = mesh
        .vertices
        .iter()
        .map(|vertex| vertex.position.map(f32::to_bits))
        .collect();
    positions.sort();
    positions
}

#[test]
fn disjoint_union_preserves_both_closed_surfaces_and_attributes() {
    let mut left = cube("Left");
    left.project_uv0_box(1.0).unwrap();
    left.weighted_normals().unwrap();
    for face in &mut left.faces {
        face.material_slot = Some(3);
    }
    let mut right = translated(cube("Right"), [3.0, 0.0, 0.0]);
    right.project_uv0_box(2.0).unwrap();
    right.weighted_normals().unwrap();
    for face in &mut right.faces {
        face.material_slot = Some(7);
    }

    let union = boolean_union_disjoint(&left, &right).unwrap();
    let stats = union.validate().unwrap();
    assert_eq!((stats.vertices, stats.edges, stats.faces), (16, 24, 12));
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(union.name, "Left Union Right");
    assert_eq!(union.uv0.len(), union.faces.len());
    assert_eq!(union.corner_normals.len(), union.faces.len());
    let mut expected_positions = positions(&left);
    expected_positions.extend(positions(&right));
    expected_positions.sort();
    assert_eq!(positions(&union), expected_positions);

    let left_ids: BTreeSet<_> = left.vertices.iter().map(|v| v.id).collect();
    let right_ids: BTreeSet<_> = right.vertices.iter().map(|v| v.id).collect();
    let union_ids: BTreeSet<_> = union.vertices.iter().map(|v| v.id).collect();
    assert!(left_ids.is_subset(&union_ids));
    assert_eq!(union_ids.len(), 16);
    assert!(right_ids.is_disjoint(&union_ids.difference(&left_ids).copied().collect()));
    assert!(union
        .vertices
        .windows(2)
        .all(|pair| pair[0].id < pair[1].id));
    assert!(union.faces.windows(2).all(|pair| pair[0].id < pair[1].id));

    assert_eq!(union.faces[..6], left.faces.to_vec()[..]);
    for face in &union.faces[6..] {
        assert!(face.material_slot == Some(7));
        assert_eq!(union.uv0[&face.id].len(), face.vertices.len());
        assert_eq!(union.corner_normals[&face.id].len(), face.vertices.len());
        assert!(face.vertices.iter().all(|id| !left_ids.contains(id)));
    }
}

#[test]
fn union_rejects_touching_or_overlapping_inputs_without_mutating_operands() {
    for offset in [[2.0, 0.0, 0.0], [1.0, 0.0, 0.0]] {
        let left = cube("Left");
        let right = translated(cube("Right"), offset);
        let left_before = serde_json::to_vec(&left).unwrap();
        let right_before = serde_json::to_vec(&right).unwrap();
        assert!(boolean_union_disjoint(&left, &right).is_err());
        assert_eq!(serde_json::to_vec(&left).unwrap(), left_before);
        assert_eq!(serde_json::to_vec(&right).unwrap(), right_before);
    }
}

#[test]
fn union_rejects_allocator_overflow_atomically() {
    // The left operand must still be a valid closed solid, so patch only the
    // allocator on a serialized cube; validation permits the high watermark.
    let mut left_value = serde_json::to_value(cube("Overflow")).unwrap();
    left_value["next_component_id"] = left_value["next_component_id"]
        .as_u64()
        .unwrap()
        .max(u64::MAX - 1)
        .into();
    let left: Mesh = serde_json::from_value(left_value).unwrap();
    let right = translated(cube("Right"), [3.0, 0.0, 0.0]);
    let error = boolean_union_disjoint(&left, &right).unwrap_err();
    assert!(error
        .to_string()
        .contains("boolean union component ID space exhausted"));
}
