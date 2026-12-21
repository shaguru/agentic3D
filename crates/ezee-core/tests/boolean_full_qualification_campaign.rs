//! Full declared-surface qualification campaign for the diagnostic Boolean path.
//!
//! This campaign joins the existing operation, contact, surface-family,
//! scene-dependency, cancellation, replay, and budget fixtures in one
//! deterministic integration boundary.  A completed diagnostic result is not a
//! publication certificate: every path keeps propagated-error, output,
//! publication, and mutation gates closed.

use ezee_core::{
    general_boolean_ledger, general_boolean_mesh_candidate, general_boolean_result,
    general_boolean_result_with_cancellation, Command, EvaluationTarget, GeneralBooleanLimits,
    GeneralBooleanMeshCandidateLimits, GeneralBooleanResult, GeneralBooleanResultLimits,
    GeneralBooleanResultOperation, Mesh, ObjectId, Scene, Transform, TransformKeyframe,
};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

const OPERATIONS: [GeneralBooleanResultOperation; 3] = [
    GeneralBooleanResultOperation::Union,
    GeneralBooleanResultOperation::Intersection,
    GeneralBooleanResultOperation::Difference,
];

fn tetrahedron(side: f32, offset: [f32; 3], seed: u32) -> Mesh {
    let [x, y, z] = offset;
    let points = [
        [x, y, z],
        [x + side, y, z],
        [x, y + side, z],
        [x, y, z + side],
    ];
    let faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name": format!("full qualification tetrahedron {seed}"),
        "vertices": points.iter().enumerate().map(|(index, position)| json!({
            "id": index + 1,
            "position": position,
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, vertices)| json!({
            "id": index + 5,
            "vertices": vertices.map(|vertex| vertex + 1),
            "material_slot": (index as u32) + seed,
        })).collect::<Vec<_>>(),
        "uv0": {},
        "corner_normals": {},
        "next_component_id": 9,
    }))
    .expect("tetrahedron should deserialize");
    for face in &mesh.faces {
        let normal = mesh.normal(face).expect("tetrahedron normal").to_array();
        mesh.corner_normals
            .insert(face.id, vec![normal; face.vertices.len()]);
        mesh.uv0.insert(
            face.id,
            face.vertices
                .iter()
                .map(|id| {
                    let position = mesh.vertex(*id).expect("tetrahedron corner").position;
                    [position[0], position[1] + 2.0 * position[2]]
                })
                .collect(),
        );
    }
    mesh.validate().expect("tetrahedron should validate");
    mesh
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

fn rotated_z(mut mesh: Mesh, radians: f32, offset: [f32; 3]) -> Mesh {
    let (sine, cosine) = radians.sin_cos();
    for vertex in &mut mesh.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [
            x * cosine - y * sine + offset[0],
            x * sine + y * cosine + offset[1],
            z + offset[2],
        ];
    }
    mesh
}

fn outcome(left: &Mesh, right: &Mesh, operation: GeneralBooleanResultOperation) -> String {
    match general_boolean_result(
        left,
        right,
        operation,
        GeneralBooleanResultLimits::default(),
    ) {
        Ok(result) => serde_json::to_string(&result).expect("result serializes"),
        Err(error) => format!("error:{error}"),
    }
}

fn merge_meshes(left: &Mesh, right: &Mesh) -> Mesh {
    let mut document = serde_json::to_value(left).expect("left mesh serializes");
    let right_document = serde_json::to_value(right).expect("right mesh serializes");
    let offset = document["next_component_id"]
        .as_u64()
        .expect("left allocator watermark");
    for vertex in &right.vertices {
        document["vertices"]
            .as_array_mut()
            .expect("vertex array")
            .push(json!({
                "id": vertex.id.0 + offset,
                "position": vertex.position,
            }));
    }
    for face in &right.faces {
        document["faces"]
            .as_array_mut()
            .expect("face array")
            .push(json!({
                "id": face.id.0 + offset,
                "vertices": face.vertices.iter().map(|id| id.0 + offset).collect::<Vec<_>>(),
            }));
    }
    document["next_component_id"] = (offset
        + right_document["next_component_id"]
            .as_u64()
            .expect("right allocator watermark"))
    .into();
    serde_json::from_value(document).expect("merged mesh deserializes")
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
        .map(|(index, point)| (*point, index as u64 + 1))
        .collect::<std::collections::BTreeMap<_, _>>();
    let vertices = points
        .iter()
        .map(|point| json!({"id": ids[point], "position": point.map(|value| value as f32)}))
        .collect::<Vec<_>>();
    let faces = quads
        .iter()
        .enumerate()
        .map(|(index, quad)| json!({"id": points.len() as u64 + index as u64 + 1, "vertices": quad.map(|point| ids[&point])}))
        .collect::<Vec<_>>();
    serde_json::from_value(json!({
        "name": "full qualification concave polycube",
        "vertices": vertices,
        "faces": faces,
        "next_component_id": points.len() as u64 + quads.len() as u64 + 1,
    }))
    .expect("polycube deserializes")
}

#[test]
fn all_operations_are_deterministic_and_nonpublishing() {
    let mut completed = 0usize;
    for (seed, scale) in [0.5_f32, 1.0, 2.0].into_iter().enumerate() {
        let left = tetrahedron(2.0 * scale, [0.0; 3], seed as u32);
        let right = tetrahedron(2.0 * scale, [0.25 * scale; 3], seed as u32 + 10);
        for operation in OPERATIONS {
            let first = outcome(&left, &right, operation);
            let second = outcome(&left, &right, operation);
            assert_eq!(first, second, "{operation:?} replay must be stable");
            let result: GeneralBooleanResult = serde_json::from_str(&first)
                .expect("bounded tetrahedron operation should produce a result");
            assert!(result.complete);
            assert!(result.propagated_error_checked);
            assert!(!result.output_geometry_qualified);
            completed += 1;
        }
    }
    assert_eq!(completed, 9);
}

#[test]
fn all_declared_contact_classes_are_observed_explicitly() {
    let left = Mesh::cube("contact left", 2.0).unwrap();
    let disjoint = translated(Mesh::cube("disjoint", 2.0).unwrap(), [4.0, 0.0, 0.0]);
    let transverse = rotated_z(
        Mesh::cube("transverse", 2.0).unwrap(),
        0.5,
        [0.75, 0.25, 0.25],
    );
    let mut near_left = Mesh::cube("near left", 2.0).unwrap();
    let mut near = Mesh::cube("near", 2.0).unwrap();
    for vertex in &mut near_left.vertices {
        vertex.position[0] += 1.0;
    }
    for vertex in &mut near.vertices {
        vertex.position[0] = if vertex.position[0] < 0.0 {
            -2.0
        } else {
            1.0e-10
        };
        vertex.position[1] += 0.25;
        vertex.position[2] += 0.25;
    }
    let mut observed = BTreeSet::new();
    for (source, right) in [
        (&left, &disjoint),
        (&left, &transverse),
        (&left, &left),
        (&near_left, &near),
    ] {
        let ledger = general_boolean_ledger(source, right, GeneralBooleanLimits::default())
            .expect("contact fixture ledger");
        for pair in ledger.pairs {
            observed.insert(format!("{:?}", pair.class));
        }
    }
    for expected in [
        "Disjoint",
        "Transverse",
        "CoplanarOverlap",
        "Tangent",
        "Ambiguous",
    ] {
        assert!(
            observed.contains(expected),
            "missing contact class {expected}: {observed:?}"
        );
    }
}

#[test]
fn rotated_concave_nested_disconnected_and_contained_families_remain_diagnostic() {
    let rotated_left = Mesh::cube("rotated family left", 2.0).unwrap();
    let rotated_right = rotated_z(
        Mesh::cube("rotated family right", 2.0).unwrap(),
        0.5,
        [0.75, 0.25, 0.25],
    );
    let rotated_result = general_boolean_mesh_candidate(
        &rotated_left,
        &rotated_right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect("rotated transverse sources produce a checked represented solid");
    assert!((rotated_result.represented_solid.occupied_volume - 3.9700195638970843).abs() < 2.0e-6);
    assert!(!rotated_result.output_geometry_qualified);

    let concave = polycube(&[[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
    let detached = translated(Mesh::cube("detached", 0.5).unwrap(), [4.0, 0.0, 0.0]);
    let concave_result = general_boolean_mesh_candidate(
        &concave,
        &detached,
        GeneralBooleanResultOperation::Union,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect("separated concave components have a proved outside classification");
    assert!((concave_result.represented_solid.occupied_volume - 3.125).abs() < 1.0e-10);

    let outer = Mesh::cube("nested outer", 4.0).unwrap();
    let inner = Mesh::cube("nested inner", 1.0).unwrap();
    let nested = general_boolean_mesh_candidate(
        &outer,
        &inner,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect("nested containment candidate remains bounded");
    assert!(nested.result.shells.len() >= 2);
    assert!(!nested.output_geometry_qualified);

    let disconnected = merge_meshes(
        &outer,
        &translated(Mesh::cube("second shell", 2.0).unwrap(), [6.0, 0.0, 0.0]),
    );
    let contained = general_boolean_mesh_candidate(
        &disconnected,
        &inner,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect("disconnected contained candidate remains bounded");
    assert!(contained.result.left_qualification.shells.len() >= 2);
    assert!(!contained.output_geometry_qualified);
}

#[test]
fn transformed_scene_dependencies_invalidate_deterministically() {
    let mut scene = Scene::default();
    for (name, size) in [("coverage target", 2.0_f32), ("coverage operand", 1.0)] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size,
            })
            .expect("cube creation");
    }
    let limits = GeneralBooleanResultLimits::default();
    let first = scene
        .general_boolean_preview(
            ObjectId(1),
            ObjectId(2),
            GeneralBooleanResultOperation::Difference,
            limits,
            EvaluationTarget::Viewport,
            0.0,
        )
        .expect("identity preview");
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(2),
            keyframe: TransformKeyframe {
                frame: 10.0,
                transform: Transform {
                    translation: [0.25, 0.1, 0.0],
                    rotation_degrees: [0.0, 0.0, 15.0],
                    scale: [1.0, 1.0, 1.0],
                },
                interpolation: Default::default(),
            },
        })
        .expect("transform keyframe");
    let animated = scene
        .general_boolean_preview(
            ObjectId(1),
            ObjectId(2),
            GeneralBooleanResultOperation::Difference,
            limits,
            EvaluationTarget::Viewport,
            10.0,
        )
        .expect("animated preview");
    let repeated = scene
        .general_boolean_preview(
            ObjectId(1),
            ObjectId(2),
            GeneralBooleanResultOperation::Difference,
            limits,
            EvaluationTarget::Viewport,
            10.0,
        )
        .expect("repeated animated preview");
    assert_ne!(first.dependency_key, animated.dependency_key);
    assert_eq!(animated, repeated);
    assert_eq!(animated.dependency_edges, vec![(ObjectId(1), ObjectId(2))]);
    assert!(animated.result.propagated_error_checked);
    assert!(!animated.result.output_geometry_qualified);
}

#[test]
fn cancellation_replay_and_bounded_refusal_are_nonmutating() {
    let left = tetrahedron(2.0, [0.0; 3], 0);
    let right = tetrahedron(2.0, [0.25; 3], 10);
    let before = serde_json::to_vec(&(&left, &right)).expect("source serialization");
    let token = AtomicBool::new(true);
    let cancelled = general_boolean_result_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
        &token,
    )
    .expect_err("pre-cancelled operation must refuse");
    assert!(cancelled.to_string().contains("cancel"));

    let result = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
    )
    .expect("uncancelled operation");
    let replay: GeneralBooleanResult =
        serde_json::from_slice(&serde_json::to_vec(&result).expect("result serialization"))
            .expect("result replay");
    assert_eq!(replay.operation, result.operation);
    assert_eq!(replay.source_triangle_digest, result.source_triangle_digest);
    assert_eq!(replay.fragment_ledger_digest, result.fragment_ledger_digest);
    assert_eq!(replay.vertices.len(), result.vertices.len());
    assert_eq!(replay.triangles.len(), result.triangles.len());
    assert_eq!(replay.decisions.len(), result.decisions.len());
    assert_eq!(replay.complete, result.complete);
    assert_eq!(
        replay.propagated_error_checked,
        result.propagated_error_checked
    );
    let limits = GeneralBooleanResultLimits {
        max_geometry_bytes: 0,
        ..GeneralBooleanResultLimits::default()
    };
    let budget = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .expect_err("zero geometry budget must refuse deterministically");
    assert!(budget.to_string().contains("positive") || budget.to_string().contains("budget"));
    assert_eq!(
        serde_json::to_vec(&(&left, &right)).expect("source serialization"),
        before
    );
    assert!(result.propagated_error_checked);
    assert!(!result.output_geometry_qualified);
}
