use ezee_core::{boolean_mesh_summary, boolean_preflight, BooleanOperandRelation, Mesh};

fn cube() -> Mesh {
    Mesh::cube("Boolean preflight", 2.0).unwrap()
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

#[test]
fn disjoint_cubes_return_deterministic_closed_solid_metadata() {
    let left = cube();
    let right = translated(cube(), [3.0, 0.0, 0.0]);
    let first = boolean_preflight(&left, &right).unwrap();
    let second = boolean_preflight(&left, &right).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.relation, BooleanOperandRelation::Disjoint);
    assert_eq!(first.left.vertices, 8);
    assert_eq!(first.left.edges, 12);
    assert_eq!(first.left.faces, 6);
    assert_eq!(first.left.boundary_edges, 0);
    assert!((first.left.volume - 8.0).abs() < 1.0e-9);
    assert!((first.right.volume - 8.0).abs() < 1.0e-9);
    assert_eq!(first.left.bounds.min, [-1.0, -1.0, -1.0]);
    assert_eq!(first.left.bounds.max, [1.0, 1.0, 1.0]);
    assert_eq!(first.right.bounds.min, [2.0, -1.0, -1.0]);
    assert_eq!(first.right.bounds.max, [4.0, 1.0, 1.0]);
    assert!(first.tolerance.is_finite() && first.tolerance > 0.0);
}

#[test]
fn touching_face_edge_and_point_are_rejected_as_ambiguous() {
    for offset in [[2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [2.0, 2.0, 2.0]] {
        let error = boolean_preflight(&cube(), &translated(cube(), offset)).unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("boolean preflight rejects touching"),
            "{text}"
        );
        let (left, right, relation, tolerance) =
            ezee_core::classify_boolean_operands(&cube(), &translated(cube(), offset)).unwrap();
        assert_eq!(relation, BooleanOperandRelation::Touching);
        assert!(left.volume > 0.0 && right.volume > 0.0);
        assert!(tolerance > 0.0);
    }
}

#[test]
fn overlapping_and_nested_bounds_are_rejected_until_intersection_exists() {
    let overlapping = boolean_preflight(&cube(), &translated(cube(), [1.0, 0.0, 0.0])).unwrap_err();
    assert!(overlapping
        .to_string()
        .contains("boolean preflight rejects overlapping"));

    let nested = boolean_preflight(
        &cube(),
        &translated(Mesh::cube("small", 0.5).unwrap(), [0.0; 3]),
    )
    .unwrap_err();
    assert!(nested
        .to_string()
        .contains("boolean preflight rejects overlapping"));
}

#[test]
fn open_nonfinite_and_reversed_operands_are_rejected_structurally() {
    let open = Mesh::plane("open", 2.0, 2.0, 1, 1).unwrap();
    let open_error = boolean_mesh_summary(&open).unwrap_err();
    assert!(open_error
        .to_string()
        .contains("boolean preflight requires closed manifold operands"));

    let mut nonfinite = cube();
    nonfinite.vertices[0].position[0] = f32::NAN;
    let nonfinite_error = boolean_mesh_summary(&nonfinite).unwrap_err();
    assert!(nonfinite_error.to_string().contains("not finite"));

    let mut reversed = cube();
    for face in &mut reversed.faces {
        face.vertices.reverse();
    }
    let reversed_error = boolean_mesh_summary(&reversed).unwrap_err();
    assert!(reversed_error
        .to_string()
        .contains("boolean preflight requires outward-oriented operands"));

    // Keep the fixture itself valid after the failed preflight checks.
    open.validate_renderable().unwrap();
}
