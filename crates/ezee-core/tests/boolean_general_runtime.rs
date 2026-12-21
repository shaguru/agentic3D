//! Product geometry entry points: independent volume, solid-angle membership,
//! closed directed incidence, lineage, and atomic-refusal oracles.

use ezee_core::{
    boolean_general_mesh, boolean_general_mesh_result,
    boolean_general_mesh_result_with_cancellation, BooleanGeneralMeshResult, ComponentId,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand, GeneralBooleanResultOperation, Mesh,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

fn tetra(offset: f32, oblique: bool, right: bool) -> Mesh {
    let transform = |[x, y, z]: [f32; 3]| {
        if oblique {
            [
                x + 0.25 * y + 0.5 * z + 7.25,
                0.5 * x + y + 0.25 * z - 3.5,
                0.25 * x + 0.5 * y + z + 2.125,
            ]
        } else {
            [x, y, z]
        }
    };
    let positions = [
        [offset; 3],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ]
    .map(transform);
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    let mut uv0 = BTreeMap::new();
    for (index, corners) in faces.iter().enumerate() {
        uv0.insert(
            (index + 5).to_string(),
            corners.map(|id| {
                let point = positions[id - 1];
                [point[0], point[if right { 2 } else { 1 }]]
            }),
        );
    }
    serde_json::from_value(json!({
        "name": "runtime tetra",
        "vertices": positions.iter().enumerate().map(|(i,p)| json!({"id":i+1,"position":p})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(i,f)| json!({"id":i+5,"vertices":f,"material_slot":i+if right {10} else {0}})).collect::<Vec<_>>(),
        "uv0": uv0,
        "next_component_id": 9,
    }))
    .unwrap()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|axis| a[axis] * b[axis]).sum()
}
fn surface(mesh: &Mesh) -> Vec<[[f64; 3]; 3]> {
    mesh.faces
        .iter()
        .flat_map(|face| {
            (1..face.vertices.len() - 1).map(move |i| {
                [face.vertices[0], face.vertices[i], face.vertices[i + 1]]
                    .map(|id| mesh.vertex(id).unwrap().position.map(f64::from))
            })
        })
        .collect()
}
fn volume(mesh: &Mesh) -> f64 {
    surface(mesh)
        .iter()
        .map(|[a, b, c]| dot(*a, cross(*b, *c)) / 6.0)
        .sum()
}
fn winding(mesh: &Mesh, point: [f64; 3]) -> f64 {
    surface(mesh)
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.map(|p| sub(p, point));
            let [la, lb, lc] = [a, b, c].map(|p| dot(p, p).sqrt());
            2.0 * dot(a, cross(b, c))
                .atan2(la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb)
        })
        .sum::<f64>()
        / (4.0 * std::f64::consts::PI)
}

fn run(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    expected_volume: f64,
) -> BooleanGeneralMeshResult {
    let before = serde_json::to_vec(&(left, right)).unwrap();
    let result = boolean_general_mesh_result(
        left,
        right,
        operation,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap_or_else(|error| panic!("{operation:?} runtime geometry rejected: {error}"));
    assert_eq!(serde_json::to_vec(&(left, right)).unwrap(), before);
    assert_eq!(result.mesh.validate().unwrap().boundary_edges, 0);
    assert!(result.mesh.corner_normals.is_empty() && result.corner_normals_cleared);
    assert_eq!(result.face_sources.len(), result.mesh.faces.len());
    assert!((volume(&result.mesh) - expected_volume).abs() < expected_volume.max(1.0) * 2.0e-6);
    assert!((result.occupied_volume - volume(&result.mesh)).abs() < 1.0e-7);
    let mut incidence =
        BTreeMap::<(ComponentId, ComponentId), Vec<(ComponentId, ComponentId)>>::new();
    let mut triangles = BTreeSet::new();
    for face in &result.mesh.faces {
        assert_eq!(face.vertices.len(), 3);
        let mut canonical = face.vertices.clone();
        canonical.sort();
        assert!(triangles.insert(canonical));
        for i in 0..3 {
            let (a, b) = (face.vertices[i], face.vertices[(i + 1) % 3]);
            incidence
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((a, b));
        }
        let source = &result.face_sources[&face.id];
        let source_mesh = if source.operand == GeneralBooleanOperand::Left {
            left
        } else {
            right
        };
        assert_eq!(
            face.material_slot,
            source_mesh
                .face(source.source_face_id)
                .unwrap()
                .material_slot
        );
        assert_eq!(
            source.reversed,
            operation == GeneralBooleanResultOperation::Difference
                && source.operand == GeneralBooleanOperand::Right
        );
    }
    assert!(incidence
        .values()
        .all(|uses| uses.len() == 2 && uses[0] == (uses[1].1, uses[1].0)));
    let first_id = serde_json::to_value(left).unwrap()["next_component_id"]
        .as_u64()
        .unwrap();
    for (i, vertex) in result.mesh.vertices.iter().enumerate() {
        assert_eq!(vertex.id.0, first_id + i as u64);
    }
    assert_eq!(
        serde_json::to_value(&result.mesh).unwrap()["next_component_id"]
            .as_u64()
            .unwrap(),
        first_id + (result.mesh.vertices.len() + result.mesh.faces.len()) as u64
    );
    result
}

#[test]
fn transverse_tetrahedra_publish_all_operations_with_volume_membership_and_attributes() {
    let left = tetra(0.0, false, false);
    let right = tetra(0.25, false, true);
    for (operation, expected) in [
        (GeneralBooleanResultOperation::Union, 899.0 / 384.0),
        (GeneralBooleanResultOperation::Intersection, 125.0 / 384.0),
        (GeneralBooleanResultOperation::Difference, 129.0 / 128.0),
    ] {
        let result = run(&left, &right, operation, expected);
        for point in [
            [0.1; 3],
            [0.4; 3],
            [0.8; 3],
            [1.2, 0.3, 0.3],
            [-0.2; 3],
            [3.0; 3],
        ] {
            let inside = |offset: f64| {
                point.iter().all(|p| *p > offset) && point.iter().sum::<f64>() < 2.0 + 3.0 * offset
            };
            let expected = match operation {
                GeneralBooleanResultOperation::Union => inside(0.0) || inside(0.25),
                GeneralBooleanResultOperation::Intersection => inside(0.0) && inside(0.25),
                GeneralBooleanResultOperation::Difference => inside(0.0) && !inside(0.25),
            };
            assert!(
                (winding(&result.mesh, point) - if expected { 1.0 } else { 0.0 }).abs() < 1.0e-6
            );
        }
        for face in &result.mesh.faces {
            let source = &result.face_sources[&face.id];
            for (corner, id) in face.vertices.iter().enumerate() {
                let position = result.mesh.vertex(*id).unwrap().position;
                let uv = result.mesh.uv0[&face.id][corner];
                let expected = [
                    position[0],
                    position[if source.operand == GeneralBooleanOperand::Right {
                        2
                    } else {
                        1
                    }],
                ];
                assert!(
                    (uv[0] - expected[0]).abs() < 2.0e-6 && (uv[1] - expected[1]).abs() < 2.0e-6
                );
            }
        }
    }
}

#[test]
fn oblique_dyadic_sources_keep_the_analytic_determinant_volume() {
    let left = tetra(0.0, true, false);
    let right = tetra(0.25, true, true);
    for (operation, expected) in [
        (GeneralBooleanResultOperation::Union, 899.0 / 384.0),
        (GeneralBooleanResultOperation::Intersection, 125.0 / 384.0),
        (GeneralBooleanResultOperation::Difference, 129.0 / 128.0),
    ] {
        run(&left, &right, operation, expected * 49.0 / 64.0);
    }
}

#[test]
fn containment_produces_a_real_cavity_with_correct_membership() {
    let left = Mesh::cube("outer", 4.0).unwrap();
    let right = Mesh::cube("inner", 1.0).unwrap();
    let result = run(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        63.0,
    );
    for (point, expected) in [
        ([0.0; 3], 0.0),
        ([1.0, 0.0, 0.0], 1.0),
        ([3.0, 0.0, 0.0], 0.0),
    ] {
        assert!((winding(&result.mesh, point) - expected).abs() < 1.0e-7);
    }
    assert!(result.face_sources.values().any(|source| source.reversed));
}

fn polycube(cells: &[[i32; 3]]) -> Mesh {
    let occupied = cells.iter().copied().collect::<BTreeSet<_>>();
    let mut quads = Vec::new();
    for &[x, y, z] in &occupied {
        for (neighbor, quad) in [
            (
                [x - 1, y, z],
                [[x, y, z], [x, y, z + 1], [x, y + 1, z + 1], [x, y + 1, z]],
            ),
            (
                [x + 1, y, z],
                [
                    [x + 1, y, z],
                    [x + 1, y + 1, z],
                    [x + 1, y + 1, z + 1],
                    [x + 1, y, z + 1],
                ],
            ),
            (
                [x, y - 1, z],
                [[x, y, z], [x + 1, y, z], [x + 1, y, z + 1], [x, y, z + 1]],
            ),
            (
                [x, y + 1, z],
                [
                    [x, y + 1, z],
                    [x, y + 1, z + 1],
                    [x + 1, y + 1, z + 1],
                    [x + 1, y + 1, z],
                ],
            ),
            (
                [x, y, z - 1],
                [[x, y, z], [x, y + 1, z], [x + 1, y + 1, z], [x + 1, y, z]],
            ),
            (
                [x, y, z + 1],
                [
                    [x, y, z + 1],
                    [x + 1, y, z + 1],
                    [x + 1, y + 1, z + 1],
                    [x, y + 1, z + 1],
                ],
            ),
        ] {
            if !occupied.contains(&neighbor) {
                quads.push(quad);
            }
        }
    }
    let points = quads.iter().flatten().copied().collect::<BTreeSet<_>>();
    let ids = points
        .iter()
        .enumerate()
        .map(|(i, p)| (*p, i + 1))
        .collect::<BTreeMap<_, _>>();
    serde_json::from_value(json!({
        "name": "concave runtime fixture",
        "vertices": points.iter().map(|p| json!({"id":ids[p],"position":p.map(|x| x as f32)})).collect::<Vec<_>>(),
        "faces": quads.iter().enumerate().map(|(i,q)| json!({"id":points.len()+i+1,"vertices":q.map(|p| ids[&p])})).collect::<Vec<_>>(),
        "next_component_id": points.len()+quads.len()+1,
    })).unwrap()
}

#[test]
fn separated_concave_components_no_longer_fail_when_a_short_ray_steps_inside_aabb() {
    let left = polycube(&[[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
    let right = translated(Mesh::cube("small detached", 0.5).unwrap(), [4.0, 0.0, 0.0]);
    let union = run(&left, &right, GeneralBooleanResultOperation::Union, 3.125);
    for (point, expected) in [
        ([0.5, 0.5, 0.5], 1.0),
        ([1.5, 1.5, 0.5], 0.0),
        ([4.0, 0.0, 0.0], 1.0),
        ([3.0, 0.0, 0.0], 0.0),
    ] {
        assert!((winding(&union.mesh, point) - expected).abs() < 1.0e-7);
    }
    run(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        3.0,
    );
}

#[test]
fn runtime_replay_preserves_allocator_and_provenance_under_storage_reordering() {
    let mut left = tetra(0.0, false, false);
    let mut right = tetra(0.25, false, true);
    let expected = run(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        129.0 / 128.0,
    );
    left.vertices.reverse();
    left.faces.reverse();
    right.vertices.reverse();
    right.faces.reverse();
    let replay = run(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        129.0 / 128.0,
    );
    assert_eq!(
        serde_json::to_vec(&expected).unwrap(),
        serde_json::to_vec(&replay).unwrap()
    );
    let simple = boolean_general_mesh(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap();
    assert_eq!(simple, replay.mesh);
}

#[test]
fn cancellation_limits_coplanar_contact_and_empty_results_refuse_atomically() {
    let left = tetra(0.0, false, false);
    let right = tetra(0.25, false, true);
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let error = boolean_general_mesh_result_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    let mut limits = GeneralBooleanMeshCandidateLimits::default();
    limits.result.max_output_triangles = 1;
    limits.output.result = limits.result;
    assert!(
        boolean_general_mesh(&left, &right, GeneralBooleanResultOperation::Union, limits)
            .unwrap_err()
            .to_string()
            .contains("limit")
    );
    assert!(boolean_general_mesh(
        &left,
        &left,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanMeshCandidateLimits::default()
    )
    .is_err());
    let disjoint = translated(right.clone(), [8.0, 0.0, 0.0]);
    assert!(boolean_general_mesh(
        &left,
        &disjoint,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanMeshCandidateLimits::default()
    )
    .unwrap_err()
    .to_string()
    .contains("empty result"));
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}

#[test]
fn recognized_box_dispatch_preserves_legacy_mesh_bytes_and_refusal_policy() {
    let mut left = Mesh::cube("box target", 2.0).unwrap();
    let mut right = translated(Mesh::cube("box tool", 2.0).unwrap(), [0.5, 0.25, 0.25]);
    left.project_uv0_box(1.0).unwrap();
    right.project_uv0_box(2.0).unwrap();
    left.weighted_normals().unwrap();
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    for (general_operation, box_operation, expected_volume) in [
        (
            GeneralBooleanResultOperation::Union,
            ezee_core::BooleanBoxOperation::Union,
            11.40625,
        ),
        (
            GeneralBooleanResultOperation::Intersection,
            ezee_core::BooleanBoxOperation::Intersection,
            4.59375,
        ),
        (
            GeneralBooleanResultOperation::Difference,
            ezee_core::BooleanBoxOperation::Difference,
            3.40625,
        ),
    ] {
        let legacy = ezee_core::boolean_axis_aligned_boxes(&left, &right, box_operation).unwrap();
        let actual = boolean_general_mesh(
            &left,
            &right,
            general_operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&legacy.mesh).unwrap(),
            serde_json::to_vec(&actual).unwrap()
        );
        assert!(actual.faces.iter().all(|face| face.vertices.len() == 4));
        assert!((volume(&actual) - expected_volume).abs() < 1.0e-10);
    }
    let touching = translated(Mesh::cube("touching", 2.0).unwrap(), [2.0, 0.0, 0.0]);
    let error = boolean_general_mesh(
        &left,
        &touching,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("touching or near-contact"));
    let error = ezee_core::boolean_general_mesh_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanMeshCandidateLimits::default(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}
