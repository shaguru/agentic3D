//! Independent production-API adversarial checks for the diagnostic G2 stage.

use ezee_core::{
    general_boolean_fragment_ledger, GeneralBooleanEventLimits, GeneralBooleanFragmentLedger,
    GeneralBooleanFragmentLimits, GeneralBooleanFragmentVertexKind, GeneralBooleanLimits,
    GeneralBooleanOperand, Mesh,
};
use serde_json::json;

fn construct(left: &Mesh, right: &Mesh) -> GeneralBooleanFragmentLedger {
    general_boolean_fragment_ledger(
        left,
        right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        GeneralBooleanFragmentLimits::default(),
    )
    .unwrap()
}

fn attributed_cube(name: &str, shift: f32) -> Mesh {
    let mut mesh = Mesh::cube(name, 2.0).unwrap();
    for vertex in &mut mesh.vertices {
        vertex.position[0] += shift;
    }
    for (index, face) in mesh.faces.iter_mut().enumerate() {
        face.material_slot = Some(index as u32);
        // Deliberately non-affine per-quad values and inter-face seams.
        mesh.uv0.insert(
            face.id,
            (0..4)
                .map(|corner| {
                    [
                        index as f32 * 11.0 + (corner * corner) as f32,
                        corner as f32,
                    ]
                })
                .collect(),
        );
    }
    mesh
}

#[test]
fn attributed_quad_fans_preserve_seams_materials_and_reordered_bytes() {
    let left = attributed_cube("left", 0.0);
    let right = attributed_cube("right", 5.0);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let result = construct(&left, &right);
    assert!(result.complete);
    assert_eq!(result.triangles.len(), 24);
    assert_eq!(result.fragment_count, 24);
    for record in &result.triangles {
        let source = if record.operand == GeneralBooleanOperand::Left {
            &left
        } else {
            &right
        };
        let face = source.face(record.source_face_id).unwrap();
        let middle = record.triangle_index as usize + 1;
        let corners = [0, middle, middle + 1];
        assert_eq!(record.material_slot, face.material_slot);
        assert_eq!(record.vertices.len(), 3);
        assert_eq!(record.fragments.len(), 1);
        assert!((record.normalized_area_sum - 0.5).abs() < 1.0e-14);
        for (vertex, corner) in record.vertices.iter().zip(corners) {
            assert_eq!(
                vertex.kind,
                GeneralBooleanFragmentVertexKind::SourceCorner(face.vertices[corner])
            );
            assert_eq!(
                vertex.point,
                source
                    .vertex(face.vertices[corner])
                    .unwrap()
                    .position
                    .map(f64::from)
            );
            assert_eq!(vertex.uv0, Some(source.uv0[&face.id][corner]));
        }
    }
    assert_eq!(serde_json::to_vec(&left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(&right).unwrap(), before.1);
    let mut reversed_left = left;
    let mut reversed_right = right;
    reversed_left.vertices.reverse();
    reversed_left.faces.reverse();
    reversed_right.vertices.reverse();
    reversed_right.faces.reverse();
    assert_eq!(
        serde_json::to_vec(&construct(&reversed_left, &reversed_right)).unwrap(),
        serde_json::to_vec(&result).unwrap()
    );
}

#[test]
fn every_reported_fragment_cap_accepts_exact_need_and_rejects_one_less_atomically() {
    let left = attributed_cube("left", 0.0);
    let right = attributed_cube("right", 5.0);
    let expected = construct(&left, &right);
    let exact = GeneralBooleanFragmentLimits {
        max_fragments: expected.fragment_count,
        max_vertices: expected.vertex_count,
        max_constraints: expected.constraint_count,
        max_planar_tests: expected.planar_tests,
        max_geometry_bytes: expected.geometry_bytes,
    };
    let run = |limits| {
        general_boolean_fragment_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            limits,
        )
    };
    assert_eq!(run(exact).unwrap(), expected);
    let cases = [
        (
            GeneralBooleanFragmentLimits {
                max_fragments: exact.max_fragments - 1,
                ..exact
            },
            "count limit",
        ),
        (
            GeneralBooleanFragmentLimits {
                max_vertices: exact.max_vertices - 1,
                ..exact
            },
            "vertex limit",
        ),
        (
            GeneralBooleanFragmentLimits {
                max_constraints: exact.max_constraints - 1,
                ..exact
            },
            "constraint limit",
        ),
        (
            GeneralBooleanFragmentLimits {
                max_planar_tests: exact.max_planar_tests - 1,
                ..exact
            },
            "planar-test limit",
        ),
        (
            GeneralBooleanFragmentLimits {
                max_geometry_bytes: exact.max_geometry_bytes - 1,
                ..exact
            },
            "geometry-byte limit",
        ),
    ];
    for (limits, label) in cases {
        let before = (
            serde_json::to_vec(&left).unwrap(),
            serde_json::to_vec(&right).unwrap(),
        );
        let error = run(limits).unwrap_err();
        assert!(error.to_string().contains(label), "{error}");
        assert_eq!(serde_json::to_vec(&left).unwrap(), before.0);
        assert_eq!(serde_json::to_vec(&right).unwrap(), before.1);
    }
}

fn tetra(offset: f32, cyclic_faces: bool) -> Mesh {
    let mut faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    if cyclic_faces {
        for corners in &mut faces {
            corners.rotate_left(1);
        }
    }
    let positions = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let mesh: Mesh = serde_json::from_value(json!({
        "name": "non-dyadic-parameter",
        "vertices": positions.iter().enumerate().map(|(index, position)| json!({"id": index + 1, "position": position})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, corners)| json!({"id": index + 5, "vertices": corners})).collect::<Vec<_>>(),
        "uv0": {}, "corner_normals": {}, "next_component_id": 9
    })).unwrap();
    mesh.validate().unwrap();
    mesh
}

#[test]
fn non_dyadic_edge_events_preserve_symbolic_diagonal_boundary_support() {
    let left = tetra(0.0, false);
    for offset in [0.31, 0.32, 0.33, 0.34, 0.35, 0.36, 0.37, 0.38, 0.39] {
        let right = tetra(offset, true);
        let result = general_boolean_fragment_ledger(
            &left,
            &right,
            GeneralBooleanLimits::default(),
            GeneralBooleanEventLimits::default(),
            GeneralBooleanFragmentLimits::default(),
        )
        .unwrap_or_else(|error| panic!("offset {offset}: {error}"));
        assert!(result.complete);
        assert_eq!(result.triangles.len(), 8);
        assert!(result.fragment_count > result.triangles.len());
        assert!(result
            .triangles
            .iter()
            .all(|record| (record.normalized_area_sum - 0.5).abs() < 1.0e-10));
    }
}

fn placed_tetra(size: f32, offset: [f32; 3]) -> Mesh {
    let mut mesh = tetra(0.0, false);
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate = *coordinate * (size / 2.0) + delta;
        }
    }
    mesh.validate().unwrap();
    mesh
}

fn combine_shells(left: &Mesh, right: &Mesh, inward_right: bool) -> Mesh {
    let mut value = serde_json::to_value(left).unwrap();
    let mut second = serde_json::to_value(right).unwrap();
    for vertex in second["vertices"].as_array_mut().unwrap() {
        vertex["id"] = (vertex["id"].as_u64().unwrap() + 100).into();
    }
    for face in second["faces"].as_array_mut().unwrap() {
        face["id"] = (face["id"].as_u64().unwrap() + 100).into();
        let corners = face["vertices"].as_array_mut().unwrap();
        for id in &mut *corners {
            *id = (id.as_u64().unwrap() + 100).into();
        }
        if inward_right {
            corners.reverse();
        }
    }
    value["vertices"]
        .as_array_mut()
        .unwrap()
        .extend(second["vertices"].as_array().unwrap().iter().cloned());
    value["faces"]
        .as_array_mut()
        .unwrap()
        .extend(second["faces"].as_array().unwrap().iter().cloned());
    value["next_component_id"] = 1000.into();
    let mesh: Mesh = serde_json::from_value(value).unwrap();
    mesh.validate().unwrap();
    mesh
}

fn assert_two_closed_loops(left: &Mesh, right: &Mesh) {
    let before = (
        serde_json::to_vec(left).unwrap(),
        serde_json::to_vec(right).unwrap(),
    );
    let ledger = construct(left, right);
    let diagonal = ledger
        .triangles
        .iter()
        .find(|record| {
            record.operand == GeneralBooleanOperand::Left && record.source_face_id.0 == 8
        })
        .unwrap();
    // Three outer vertices plus six loop vertices. A triangulation of this
    // convex hull has 2*9 - 2 - 3 = 13 faces, including both loop interiors.
    assert_eq!(diagonal.vertices.len(), 9);
    assert_eq!(diagonal.constraints.len(), 9);
    assert_eq!(diagonal.fragments.len(), 13);
    assert!((diagonal.normalized_area_sum - 0.5).abs() < 1.0e-12);
    assert!(diagonal
        .fragments
        .iter()
        .all(|fragment| fragment.normalized_area > 0.0));
    assert_eq!(serde_json::to_vec(left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(right).unwrap(), before.1);
}

#[test]
fn two_disconnected_internal_cut_loops_keep_complete_parent_triangle_coverage() {
    let left = placed_tetra(8.0, [0.0, 0.0, 0.0]);
    let first = placed_tetra(2.0, [0.5, 0.5, 6.0]);
    let second = placed_tetra(2.0, [4.0, 0.5, 2.5]);
    let right = combine_shells(&first, &second, false);
    assert_two_closed_loops(&left, &right);
}

#[test]
fn nested_internal_cut_loops_keep_both_cavity_regions_for_later_classification() {
    let left = placed_tetra(8.0, [0.0, 0.0, 0.0]);
    let outer = placed_tetra(3.0, [1.0, 1.0, 5.0]);
    let inner = placed_tetra(1.5, [1.25, 1.25, 5.25]);
    let right = combine_shells(&outer, &inner, true);
    assert_two_closed_loops(&left, &right);
}
