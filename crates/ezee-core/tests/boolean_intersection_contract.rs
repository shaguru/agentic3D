//! First generalized-Boolean boundary: two overlapping axis-aligned cubes.
//!
//! The bounded box kernel now clips and stitches this fixture. The legacy
//! disjoint-only API retains its conservative guard; arbitrary polygon CSG
//! remains a separate implementation milestone.

use ezee_core::{
    boolean_axis_aligned_boxes, boolean_preflight, boolean_union_disjoint,
    classify_boolean_operands, BooleanBoxOperation, BooleanOperandRelation, Mesh,
};

#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxOracle {
    min: [f64; 3],
    max: [f64; 3],
    volume: f64,
    vertices: usize,
    edges: usize,
    faces: usize,
    triangles: usize,
    boundary_edges: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct OverlappingCubeOracle {
    intersection: BoxOracle,
    left_difference: BoxOracle,
    right_difference: BoxOracle,
    union_volume: f64,
}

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

/// Analytic result for left=[-1,1]x[-1,1]x[-1,1] and
/// right=[0,2]x[-1,1]x[-1,1].
fn overlapping_cube_oracle() -> OverlappingCubeOracle {
    let solid_counts = (8, 12, 6, 12, 0);
    let box_oracle = |min, max, volume| BoxOracle {
        min,
        max,
        volume,
        vertices: solid_counts.0,
        edges: solid_counts.1,
        faces: solid_counts.2,
        triangles: solid_counts.3,
        boundary_edges: solid_counts.4,
    };

    OverlappingCubeOracle {
        // The overlap is a 1 x 2 x 2 rectangular solid.
        intersection: box_oracle([0.0, -1.0, -1.0], [1.0, 1.0, 1.0], 4.0),
        // Each ordered difference leaves one 1 x 2 x 2 half of its source.
        left_difference: box_oracle([-1.0, -1.0, -1.0], [0.0, 1.0, 1.0], 4.0),
        right_difference: box_oracle([1.0, -1.0, -1.0], [2.0, 1.0, 1.0], 4.0),
        union_volume: 12.0,
    }
}

#[test]
fn overlapping_cube_fixture_records_oracle_and_current_kernel_guard() {
    let left = cube("left-overlap");
    let right = translated(cube("right-overlap"), [1.0, 0.0, 0.0]);
    let oracle = overlapping_cube_oracle();

    let (left_summary, right_summary, relation, tolerance) =
        classify_boolean_operands(&left, &right).unwrap();
    assert_eq!(relation, BooleanOperandRelation::Overlapping);
    assert!(tolerance.is_finite() && tolerance > 0.0);
    assert_eq!(left_summary.bounds.min, [-1.0, -1.0, -1.0]);
    assert_eq!(left_summary.bounds.max, [1.0, 1.0, 1.0]);
    assert_eq!(right_summary.bounds.min, [0.0, -1.0, -1.0]);
    assert_eq!(right_summary.bounds.max, [2.0, 1.0, 1.0]);
    assert!((left_summary.volume - 8.0).abs() < 1.0e-9);
    assert!((right_summary.volume - 8.0).abs() < 1.0e-9);

    assert_eq!(oracle.intersection.volume, 4.0);
    assert_eq!(oracle.left_difference.volume, 4.0);
    assert_eq!(oracle.right_difference.volume, 4.0);
    assert_eq!(oracle.intersection.vertices, 8);
    assert_eq!(oracle.intersection.edges, 12);
    assert_eq!(oracle.intersection.faces, 6);
    assert_eq!(oracle.intersection.triangles, 12);
    assert_eq!(oracle.intersection.boundary_edges, 0);
    assert_eq!(oracle.union_volume, 8.0 + 8.0 - 4.0);

    // This diagnostic is the supported behavior until a split/stitch kernel
    // exists. Keep it stable so clients can distinguish unsupported overlap
    // from malformed operands or a transaction failure.
    let preflight_error = boolean_preflight(&left, &right).unwrap_err();
    assert!(preflight_error
        .to_string()
        .contains("boolean preflight rejects overlapping operands until the intersection kernel is implemented"));
    assert!(boolean_union_disjoint(&left, &right).is_err());
}

#[test]
fn overlapping_cube_intersection_and_difference_match_oracle() {
    let oracle = overlapping_cube_oracle();
    let left = cube("left-overlap");
    let right = translated(cube("right-overlap"), [1.0, 0.0, 0.0]);
    for (a, b, operation, expected) in [
        (
            &left,
            &right,
            BooleanBoxOperation::Intersection,
            oracle.intersection,
        ),
        (
            &left,
            &right,
            BooleanBoxOperation::Difference,
            oracle.left_difference,
        ),
        (
            &right,
            &left,
            BooleanBoxOperation::Difference,
            oracle.right_difference,
        ),
    ] {
        let result = boolean_axis_aligned_boxes(a, b, operation).unwrap();
        let stats = result.mesh.validate().unwrap();
        assert_eq!(stats.vertices, expected.vertices);
        assert_eq!(stats.edges, expected.edges);
        assert_eq!(stats.faces, expected.faces);
        assert_eq!(stats.triangles, expected.triangles);
        assert_eq!(stats.boundary_edges, expected.boundary_edges);
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for vertex in &result.mesh.vertices {
            for axis in 0..3 {
                min[axis] = min[axis].min(f64::from(vertex.position[axis]));
                max[axis] = max[axis].max(f64::from(vertex.position[axis]));
            }
        }
        assert_eq!(min, expected.min);
        assert_eq!(max, expected.max);
        let volume = (0..3).map(|axis| max[axis] - min[axis]).product::<f64>();
        assert_eq!(volume, expected.volume);
        assert_eq!(result.face_sources.len(), result.mesh.faces.len());
    }
    let union = boolean_axis_aligned_boxes(&left, &right, BooleanBoxOperation::Union).unwrap();
    let stats = union.mesh.validate().unwrap();
    assert_eq!(
        (stats.vertices, stats.edges, stats.faces, stats.triangles),
        (16, 28, 14, 28)
    );
    let summary = ezee_core::boolean_mesh_summary(&union.mesh).unwrap();
    assert!((summary.volume - oracle.union_volume).abs() < 1.0e-9);
}
