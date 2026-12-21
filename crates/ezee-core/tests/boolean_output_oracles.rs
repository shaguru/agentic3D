//! Independent represented-output controls and production qualification witnesses.

use ezee_core::{
    general_boolean_mesh_candidate, general_boolean_output_audit, general_boolean_output_budget,
    general_boolean_output_graph_audit, general_boolean_result, ComponentId,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand, GeneralBooleanOutputLimits,
    GeneralBooleanResultLimits, GeneralBooleanResultOperation, GeneralBooleanResultTriangle,
    GeneralBooleanResultVertex, GeneralBooleanResultVertexKind, Mesh,
};
use serde_json::json;
use std::collections::BTreeMap;

const TETRA_FACES: [[u32; 3]; 4] = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];

fn subtract(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter().zip(b).map(|(a, b)| a * b).sum()
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn independent_volume(points: &[[f64; 3]], triangles: &[[u32; 3]]) -> f64 {
    let origin = points[0];
    triangles
        .iter()
        .map(|indices| {
            let [a, b, c] = indices.map(|index| subtract(points[index as usize], origin));
            dot(a, cross(b, c)) / 6.0
        })
        .sum()
}

fn independent_winding(points: &[[f64; 3]], triangles: &[[u32; 3]], sample: [f64; 3]) -> f64 {
    triangles
        .iter()
        .map(|indices| {
            let [a, b, c] = indices.map(|index| subtract(points[index as usize], sample));
            let [na, nb, nc] = [a, b, c].map(|value| dot(value, value).sqrt());
            let denominator = na * nb * nc + dot(a, b) * nc + dot(b, c) * na + dot(c, a) * nb;
            2.0 * dot(a, cross(b, c)).atan2(denominator)
        })
        .sum::<f64>()
        / (4.0 * std::f64::consts::PI)
}

fn indexed_mesh(mesh: &Mesh) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let vertex_indices = mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(index, vertex)| (vertex.id, index as u32))
        .collect::<BTreeMap<_, _>>();
    let points = mesh
        .vertices
        .iter()
        .map(|vertex| vertex.position.map(f64::from))
        .collect();
    let triangles = mesh
        .faces
        .iter()
        .map(|face| {
            assert_eq!(face.vertices.len(), 3);
            std::array::from_fn(|corner| vertex_indices[&face.vertices[corner]])
        })
        .collect();
    (points, triangles)
}

fn independent_closed_incidence(triangles: &[[u32; 3]]) {
    let mut incidence = BTreeMap::<(u32, u32), Vec<(u32, u32)>>::new();
    for triangle in triangles {
        for edge in 0..3 {
            let (a, b) = (triangle[edge], triangle[(edge + 1) % 3]);
            assert_ne!(a, b);
            incidence
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((a, b));
        }
    }
    for uses in incidence.values() {
        assert_eq!(uses.len(), 2, "open or nonmanifold edge: {uses:?}");
        assert_eq!(uses[0], (uses[1].1, uses[1].0));
    }
}

fn tetra_points(side: f64, offset: [f64; 3]) -> [[f64; 3]; 4] {
    [
        offset,
        [offset[0] + side, offset[1], offset[2]],
        [offset[0], offset[1] + side, offset[2]],
        [offset[0], offset[1], offset[2] + side],
    ]
}

fn tetra_mesh(side: f32, offset: [f32; 3], material_offset: u32) -> Mesh {
    let positions = tetra_points(f64::from(side), offset.map(f64::from));
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name":"independent output tetrahedron",
        "vertices":positions.iter().enumerate().map(|(i,p)| json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces":TETRA_FACES.iter().enumerate().map(|(i,t)| json!({"id":i+5,"vertices":t.map(|v| v+1),"material_slot":i as u32+material_offset})).collect::<Vec<_>>(),
        "uv0":{},"corner_normals":{},"next_component_id":9
    })).unwrap();
    for face in &mesh.faces {
        let corners = face
            .vertices
            .iter()
            .map(|id| {
                let position = mesh.vertex(*id).unwrap().position;
                [position[0], position[1] + 2.0 * position[2]]
            })
            .collect();
        mesh.uv0.insert(face.id, corners);
    }
    mesh
}

fn cube(side: f32, center: [f32; 3]) -> Mesh {
    let mut mesh = Mesh::cube("independent output cube", side).unwrap();
    for vertex in &mut mesh.vertices {
        for (axis, shift) in center.into_iter().enumerate() {
            vertex.position[axis] += shift;
        }
    }
    mesh
}

fn graph(
    points: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
) -> (
    Vec<GeneralBooleanResultVertex>,
    Vec<GeneralBooleanResultTriangle>,
) {
    let vertices = points
        .into_iter()
        .enumerate()
        .map(|(index, point)| GeneralBooleanResultVertex {
            kind: GeneralBooleanResultVertexKind::SourceCorner {
                operand: GeneralBooleanOperand::Left,
                id: ComponentId(index as u64 + 1),
            },
            point,
        })
        .collect();
    let triangles = triangles
        .into_iter()
        .enumerate()
        .map(|(index, vertices)| GeneralBooleanResultTriangle {
            vertices,
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(index as u64 + 100),
            source_triangle_index: index as u32,
            triangle_index: 0,
            fragment_index: 0,
            reversed: false,
            uv0: None,
            material_slot: None,
        })
        .collect();
    (vertices, triangles)
}

fn two_tetra_graph(
    offset: [f64; 3],
) -> (
    Vec<GeneralBooleanResultVertex>,
    Vec<GeneralBooleanResultTriangle>,
) {
    let mut points = tetra_points(4.0, [0.0; 3]).to_vec();
    points.extend(tetra_points(4.0, offset));
    let mut triangles = TETRA_FACES.to_vec();
    triangles.extend(TETRA_FACES.map(|face| face.map(|index| index + 4)));
    graph(points, triangles)
}

#[test]
fn independent_binary32_controls_prove_collision_and_translation_spacing() {
    // At 2^24 the upper binary32 spacing is exactly two. Both represented f64
    // values below therefore round to the same f32 despite being unequal.
    let base = 16_777_216.0_f64;
    assert_ne!(base, base + 0.5);
    assert_eq!((base as f32).to_bits(), ((base + 0.5) as f32).to_bits());
    let bits = (base as f32).to_bits();
    assert_eq!(f64::from(f32::from_bits(bits + 1)) - base, 2.0);
    let translated = 1_048_576.0_f32;
    assert_eq!(f32::from_bits(translated.to_bits() + 1) - translated, 0.125);
    // Check the smallest subnormal by its representation. `powi(-149)` may
    // underflow differently across platform math implementations.
    assert_eq!(f32::from_bits(1).to_bits(), 1);
    assert!(f32::from_bits(f32::MAX.to_bits() - 1).is_finite());
}

#[test]
fn independent_closed_graph_has_a_strict_crossing_between_distinct_shells() {
    let (vertices, triangles) = two_tetra_graph([0.5; 3]);
    let indices = triangles
        .iter()
        .map(|triangle| triangle.vertices)
        .collect::<Vec<_>>();
    independent_closed_incidence(&indices);
    let points = vertices
        .iter()
        .map(|vertex| vertex.point)
        .collect::<Vec<_>>();
    assert!((independent_volume(&points, &indices) - 64.0 / 3.0).abs() < 1.0e-12);
    // B's first edge runs from sum=1.5 to sum=5.5, crossing A's slant face
    // x+y+z=4 at t=5/8. Every coordinate is strictly positive, so the
    // intersection (3,1/2,1/2) lies in that face's relative interior.
    let t = 5.0 / 8.0;
    let crossing = std::array::from_fn::<_, 3, _>(|axis| {
        points[4][axis] + t * (points[5][axis] - points[4][axis])
    });
    assert_eq!(crossing, [3.0, 0.5, 0.5]);
    assert!(crossing.into_iter().all(|coordinate| coordinate > 0.0));
    assert_eq!(crossing.into_iter().sum::<f64>(), 4.0);
}

#[test]
fn output_audit_rejects_closed_but_self_intersecting_shells() {
    let left = cube(8.0, [0.0; 3]);
    let right = cube(8.0, [12.0, 0.0, 0.0]);
    let budget = general_boolean_output_budget(&left, &right).unwrap();
    let (vertices, triangles) = two_tetra_graph([0.5; 3]);
    independent_closed_incidence(
        &triangles
            .iter()
            .map(|triangle| triangle.vertices)
            .collect::<Vec<_>>(),
    );
    assert!(general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
}

#[test]
fn output_audit_refuses_vertex_face_gap_despite_separated_vertex_pairs() {
    let source_left = cube(8.0, [0.0; 3]);
    let source_right = cube(8.0, [12.0, 0.0, 0.0]);
    let budget = general_boolean_output_budget(&source_left, &source_right).unwrap();
    let delta = 2.0_f64.powi(-21);
    let mut points = tetra_points(4.0, [0.0; 3]).to_vec();
    points.extend(tetra_points(0.5, [1.0, 1.0, 2.0 + delta]));
    let mut triangles = TETRA_FACES.to_vec();
    triangles.extend(TETRA_FACES.map(|face| face.map(|index| index + 4)));
    independent_closed_incidence(&triangles);
    assert!(points.iter().all(|point| point
        .iter()
        .all(|coordinate| f64::from(*coordinate as f32) == *coordinate)));
    // Every B point has x+y+z >= 4+delta, whereas every point inside A has
    // x+y+z <= 4. Thus the shells are disjoint. B's first vertex is delta/sqrt(3)
    // from the strict interior of A's slant triangle, below the feature budget.
    assert!(points[4..]
        .iter()
        .all(|point| point.iter().sum::<f64>() > 4.0));
    assert!(delta / 3.0_f64.sqrt() < budget.min_feature_gap);
    for (index, point) in points.iter().enumerate() {
        for other in &points[index + 1..] {
            let difference = subtract(*point, *other);
            assert!(dot(difference, difference).sqrt() > budget.min_feature_gap);
        }
    }
    let (vertices, triangles) = graph(points, triangles);
    assert!(general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
}

#[test]
fn closed_positive_volume_folded_octahedron_rejects_extra_shared_vertex_contact() {
    let points = vec![
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.75, 0.75, 0.75],
    ];
    let triangles = vec![
        [4, 0, 1],
        [4, 1, 2],
        [4, 2, 3],
        [4, 3, 0],
        [5, 1, 0],
        [5, 2, 1],
        [5, 3, 2],
        [5, 0, 3],
    ];
    independent_closed_incidence(&triangles);
    assert!((independent_volume(&points, &triangles) - 1.0 / 6.0).abs() < 1.0e-12);
    // Triangles [4,0,1] and [5,2,1] share the vertex [0,1,0]. Their
    // intersection also contains [1/13,6/13,6/13]: the 5->2 edge at t=5/13.
    // Every coordinate is positive, so this lies strictly inside the first
    // triangle x+y+z=1, far from the permitted shared point.
    let crossing = std::array::from_fn::<_, 3, _>(|axis| {
        points[5][axis] + (5.0 / 13.0) * (points[2][axis] - points[5][axis])
    });
    for (coordinate, numerator) in crossing.into_iter().zip([1.0, 6.0, 6.0]) {
        assert!((coordinate - numerator / 13.0).abs() < 1.0e-15);
        assert!(coordinate > 0.0);
    }
    let budget =
        general_boolean_output_budget(&cube(4.0, [0.0; 3]), &cube(4.0, [6.0, 0.0, 0.0])).unwrap();
    let (vertices, triangles) = graph(points, triangles);
    assert!(general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
}

#[test]
fn output_audit_refuses_collapsed_f32_features_and_nonfinite_downcasts() {
    let left = cube(16.0, [16_777_216.0; 3]);
    let right = cube(16.0, [16_777_248.0, 16_777_216.0, 16_777_216.0]);
    let budget = general_boolean_output_budget(&left, &right).unwrap();
    let base = 16_777_216.0;
    let points = vec![
        [base; 3],
        [base + 0.5, base, base],
        [base, base + 8.0, base],
        [base, base, base + 8.0],
    ];
    assert_eq!(
        points[0].map(|p| (p as f32).to_bits()),
        points[1].map(|p| (p as f32).to_bits())
    );
    let (vertices, triangles) = graph(points, TETRA_FACES.to_vec());
    assert!(general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());

    let budget =
        general_boolean_output_budget(&cube(8.0, [0.0; 3]), &cube(8.0, [12.0, 0.0, 0.0])).unwrap();
    let (mut vertices, triangles) =
        graph(tetra_points(4.0, [0.0; 3]).to_vec(), TETRA_FACES.to_vec());
    vertices[0].point[0] = f64::MAX;
    assert!(!(vertices[0].point[0] as f32).is_finite());
    assert!(general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
}

#[test]
fn translation_increases_budget_and_refuses_resolved_f64_small_features() {
    let left = tetra_mesh(2.0, [0.0; 3], 0);
    let right = tetra_mesh(2.0, [0.25; 3], 10);
    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap();
    let origin_budget = general_boolean_output_budget(&left, &right).unwrap();
    general_boolean_output_graph_audit(
        &result.vertices,
        &result.triangles,
        origin_budget,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();

    let translation = 1_048_576.0_f32;
    let translated_left = tetra_mesh(2.0, [translation; 3], 0);
    let translated_right = tetra_mesh(2.0, [translation + 0.25; 3], 10);
    let translated_budget =
        general_boolean_output_budget(&translated_left, &translated_right).unwrap();
    assert!(translated_budget.max_f32_spacing >= 0.125);
    assert!(translated_budget.error_budget >= 0.25);
    assert!(translated_budget.min_feature_gap >= 2.0);
    let mut vertices = result.vertices.clone();
    for vertex in &mut vertices {
        vertex.point = vertex
            .point
            .map(|coordinate| coordinate + f64::from(translation));
    }
    // The source and result coordinates remain distinct and exactly stored;
    // rejection is the explicit conservative feature policy, not a collapse.
    assert!(vertices.iter().all(|vertex| vertex
        .point
        .iter()
        .all(|coordinate| f64::from(*coordinate as f32) == *coordinate)));
    assert!(general_boolean_output_graph_audit(
        &vertices,
        &result.triangles,
        translated_budget,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
}

#[test]
fn actual_tetra_candidates_preserve_analytic_volume_incidence_attributes_and_ids() {
    let left = tetra_mesh(2.0, [0.0; 3], 0);
    let right = tetra_mesh(2.0, [0.25; 3], 10);
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    for (operation, expected_volume) in [
        (GeneralBooleanResultOperation::Union, 899.0 / 384.0),
        (GeneralBooleanResultOperation::Intersection, 125.0 / 384.0),
        (GeneralBooleanResultOperation::Difference, 129.0 / 128.0),
    ] {
        let candidate = general_boolean_mesh_candidate(
            &left,
            &right,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap_or_else(|error| panic!("{operation:?} rejected analytic tetra candidate: {error}"));
        assert!(candidate.complete && candidate.binary32_candidate_checked);
        assert!(!candidate.output_geometry_qualified);
        assert!(!candidate.result.output_geometry_qualified);
        assert_eq!(candidate.mesh.corner_normals.len(), 0);
        assert_eq!(candidate.allocation.first_component_id, 9);
        assert_eq!(
            candidate.allocation.vertex_ids.len(),
            candidate.mesh.vertices.len()
        );
        assert_eq!(
            candidate.allocation.face_ids.len(),
            candidate.mesh.faces.len()
        );
        let points = candidate
            .mesh
            .vertices
            .iter()
            .map(|vertex| vertex.position.map(f64::from))
            .collect::<Vec<_>>();
        assert_eq!(
            candidate
                .mesh
                .vertices
                .iter()
                .map(|vertex| vertex.position)
                .collect::<Vec<_>>(),
            candidate.output_audit.positions_f32
        );
        let indices = candidate
            .mesh
            .faces
            .iter()
            .map(|face| {
                assert_eq!(face.vertices.len(), 3);
                std::array::from_fn(|corner| (face.vertices[corner].0 - 9) as u32)
            })
            .collect::<Vec<_>>();
        independent_closed_incidence(&indices);
        assert!((independent_volume(&points, &indices) - expected_volume).abs() < 1.0e-7);
        for (index, vertex) in candidate.mesh.vertices.iter().enumerate() {
            assert_eq!(vertex.id.0, 9 + index as u64);
        }
        for (index, (face, triangle)) in candidate
            .mesh
            .faces
            .iter()
            .zip(&candidate.result.triangles)
            .enumerate()
        {
            assert_eq!(
                face.id.0,
                9 + candidate.mesh.vertices.len() as u64 + index as u64
            );
            assert_eq!(face.material_slot, triangle.material_slot);
            assert_eq!(
                candidate.mesh.uv0.get(&face.id).map(Vec::as_slice),
                triangle.uv0.as_ref().map(<[[f32; 2]; 3]>::as_slice)
            );
            for (corner, point_index) in triangle.vertices.into_iter().enumerate() {
                let point = candidate.output_audit.positions_f32[point_index as usize];
                let uv = candidate.mesh.uv0[&face.id][corner];
                assert!((uv[0] - point[0]).abs() < 1.0e-6);
                assert!((uv[1] - point[1] - 2.0 * point[2]).abs() < 1.0e-6);
            }
        }
        assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    }
}

#[test]
fn cavity_and_disconnected_candidates_preserve_represented_membership() {
    let left = cube(4.0, [0.0; 3]);
    let inner = cube(1.0, [0.0; 3]);
    let before = serde_json::to_vec(&(&left, &inner)).unwrap();
    let cavity = general_boolean_mesh_candidate(
        &left,
        &inner,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap();
    let (points, triangles) = indexed_mesh(&cavity.mesh);
    independent_closed_incidence(&triangles);
    assert!((independent_volume(&points, &triangles) - 63.0).abs() < 1.0e-10);
    for (sample, expected) in [
        ([0.125, 0.125, 0.125], 0.0),
        ([1.125, 0.125, 0.125], 1.0),
        ([3.125, 0.125, 0.125], 0.0),
    ] {
        assert!((independent_winding(&points, &triangles, sample) - expected).abs() < 1.0e-10);
    }
    assert!(!cavity.output_geometry_qualified);
    assert_eq!(serde_json::to_vec(&(&left, &inner)).unwrap(), before);

    let right = cube(1.0, [4.0, 0.0, 0.0]);
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let detached = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap();
    let (points, triangles) = indexed_mesh(&detached.mesh);
    independent_closed_incidence(&triangles);
    assert!((independent_volume(&points, &triangles) - 65.0).abs() < 1.0e-10);
    for (sample, expected) in [
        ([0.125, 0.125, 0.125], 1.0),
        ([3.125, 0.125, 0.125], 0.0),
        ([4.125, 0.125, 0.125], 1.0),
    ] {
        assert!((independent_winding(&points, &triangles, sample) - expected).abs() < 1.0e-10);
    }
    assert!(!detached.output_geometry_qualified);
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}

#[test]
fn raw_disconnected_graph_audit_enforces_exact_caps_and_is_immutable() {
    let left = cube(8.0, [0.0; 3]);
    let right = cube(8.0, [12.0, 0.0, 0.0]);
    let budget = general_boolean_output_budget(&left, &right).unwrap();
    let (vertices, triangles) = two_tetra_graph([12.0, 0.0, 0.0]);
    let before = serde_json::to_vec(&(&vertices, &triangles)).unwrap();
    let baseline = general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();
    assert!(baseline.complete);
    assert!(!baseline.output_geometry_qualified);
    assert!(!baseline.propagated_error_certified);
    let exact = GeneralBooleanOutputLimits {
        max_vertices: vertices.len(),
        max_triangles: triangles.len(),
        max_triangle_pair_tests: baseline.triangle_pair_tests,
        max_vertex_pair_tests: baseline.vertex_pair_tests,
        max_feature_tests: baseline.feature_tests,
        max_geometry_bytes: baseline.geometry_bytes,
        ..GeneralBooleanOutputLimits::default()
    };
    general_boolean_output_graph_audit(&vertices, &triangles, budget, exact).unwrap();
    for lane in 0..6 {
        let mut limits = exact;
        match lane {
            0 => limits.max_vertices -= 1,
            1 => limits.max_triangles -= 1,
            2 => limits.max_triangle_pair_tests -= 1,
            3 => limits.max_vertex_pair_tests -= 1,
            4 => limits.max_feature_tests -= 1,
            5 => limits.max_geometry_bytes -= 1,
            _ => unreachable!(),
        }
        assert!(
            general_boolean_output_graph_audit(&vertices, &triangles, budget, limits).is_err(),
            "cap lane {lane}"
        );
        assert_eq!(
            serde_json::to_vec(&(&vertices, &triangles)).unwrap(),
            before
        );
    }
}

#[test]
fn fresh_source_audit_does_not_trust_mutated_result_provenance() {
    let left = tetra_mesh(2.0, [0.0; 3], 0);
    let right = tetra_mesh(2.0, [0.25; 3], 10);
    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap();
    general_boolean_output_audit(
        &left,
        &right,
        &result,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();
    let mut changed = result.clone();
    changed.triangles[0].source_face_id = ComponentId(u64::MAX - 1);
    assert!(general_boolean_output_audit(
        &left,
        &right,
        &changed,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
    let mut changed = result.clone();
    changed.triangles[0].material_slot = Some(999);
    assert!(general_boolean_output_audit(
        &left,
        &right,
        &changed,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
    let mut changed = result;
    changed.triangles[0].uv0.as_mut().unwrap()[0][0] += 0.5;
    assert!(general_boolean_output_audit(
        &left,
        &right,
        &changed,
        GeneralBooleanOutputLimits::default()
    )
    .is_err());
}
