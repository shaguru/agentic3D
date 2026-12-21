//! Independent seeded coverage for the current generalized Boolean diagnostic boundaries.
//!
//! This campaign intentionally exercises the shipped diagnostic surfaces without
//! treating a successful bounded case as publication qualification.

use ezee_core::{
    general_boolean_mesh_apply_plan, general_boolean_mesh_candidate,
    general_boolean_mesh_candidate_with_cancellation, general_boolean_output_budget,
    general_boolean_output_budget_with_cancellation, general_boolean_result, Command,
    EvaluationTarget, GeneralBooleanMeshCandidateLimits, GeneralBooleanResultLimits,
    GeneralBooleanResultOperation, Mesh, ObjectId, Scene,
};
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
    let mut mesh: Mesh = serde_json::from_value(serde_json::json!({
        "name": format!("seeded qualification tetrahedron {seed}"),
        "vertices": points.iter().enumerate().map(|(index, position)| serde_json::json!({
            "id": index + 1,
            "position": position,
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, vertices)| serde_json::json!({
            "id": index + 5,
            "vertices": vertices.map(|vertex| vertex + 1),
            "material_slot": (index as u32) + seed,
        })).collect::<Vec<_>>(),
        "uv0": {},
        "corner_normals": {},
        "next_component_id": 9,
    }))
    .expect("seeded tetrahedron should deserialize");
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
    mesh.validate().expect("seeded tetrahedron should validate");
    mesh
}

#[test]
fn seeded_operation_and_scale_matrix_keeps_diagnostic_gates_closed() {
    let mut completed = 0usize;
    for (seed, scale) in [0.5_f32, 1.0, 2.0].into_iter().enumerate() {
        let left = tetrahedron(2.0 * scale, [0.0; 3], seed as u32);
        let right = tetrahedron(2.0 * scale, [0.25 * scale; 3], seed as u32 + 10);
        for operation in OPERATIONS {
            let result = general_boolean_result(
                &left,
                &right,
                operation,
                GeneralBooleanResultLimits::default(),
            )
            .expect("seeded tetrahedron operation should remain in the bounded campaign scope");
            assert!(result.complete);
            assert_eq!(result.operation, operation);
            assert!(!result.output_geometry_qualified);
            assert!(result.propagated_error_checked);
            assert!(result.propagated_error_bound.is_finite());
            completed += 1;
        }
    }
    assert_eq!(completed, 9);
}

#[test]
fn seeded_preview_cache_changes_with_operation_frame_and_transform() {
    let mut scene = Scene::default();
    for (name, size) in [
        ("campaign target", 2.0_f32),
        ("campaign operand", 1.0),
        ("campaign spare", 0.75),
    ] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size,
            })
            .expect("campaign cube creation");
    }
    let before = scene.digest().expect("scene digest");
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
        .expect("first preview");
    let repeated = scene
        .general_boolean_preview(
            ObjectId(1),
            ObjectId(2),
            GeneralBooleanResultOperation::Difference,
            limits,
            EvaluationTarget::Viewport,
            0.0,
        )
        .expect("repeated preview");
    assert_eq!(first, repeated);
    assert_eq!(scene.general_boolean_preview_cache_stats().hits, 1);

    let union = scene
        .general_boolean_preview(
            ObjectId(1),
            ObjectId(2),
            GeneralBooleanResultOperation::Union,
            limits,
            EvaluationTarget::Viewport,
            0.0,
        )
        .expect("operation variant preview");
    let render = scene
        .general_boolean_preview(
            ObjectId(1),
            ObjectId(2),
            GeneralBooleanResultOperation::Difference,
            limits,
            EvaluationTarget::Render,
            1.0,
        )
        .expect("target/frame variant preview");
    assert_ne!(first.dependency_key, union.dependency_key);
    assert_ne!(first.dependency_key, render.dependency_key);
    assert_eq!(first.dependency_edges, vec![(ObjectId(1), ObjectId(2))]);
    assert_eq!(scene.digest().expect("scene digest after previews"), before);
}

#[test]
fn seeded_output_cancellation_and_weighted_budget_refuse_without_mutation() {
    let left = tetrahedron(2.0, [0.0; 3], 0);
    let right = tetrahedron(2.0, [0.25; 3], 10);
    let before = serde_json::to_vec(&(&left, &right)).expect("source serialization");
    let budget = general_boolean_output_budget(&left, &right).expect("output budget");
    assert!(budget.error_budget.is_finite() && budget.error_budget > 0.0);

    let token = AtomicBool::new(true);
    let cancelled_budget = general_boolean_output_budget_with_cancellation(&left, &right, &token)
        .expect_err("pre-cancelled output budget must refuse");
    assert!(cancelled_budget.to_string().contains("cancel"));
    let cancelled_candidate = general_boolean_mesh_candidate_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
        &token,
    )
    .expect_err("pre-cancelled candidate must refuse");
    assert!(cancelled_candidate.to_string().contains("cancel"));

    let mut limits = GeneralBooleanMeshCandidateLimits::default();
    let candidate = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .expect("candidate for weighted-budget campaign");
    limits.max_geometry_bytes = candidate.geometry_bytes - 1;
    let over_budget = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .expect_err("one-byte-under weighted budget must refuse");
    assert!(over_budget.to_string().contains("geometry-byte"));
    assert_eq!(
        serde_json::to_vec(&(&left, &right)).expect("source serialization"),
        before
    );
}

#[test]
fn seeded_apply_plan_replay_and_tamper_refusal_keep_gates_closed() {
    let left = tetrahedron(2.0, [0.0; 3], 0);
    let right = tetrahedron(2.0, [0.25; 3], 10);
    let limits = GeneralBooleanMeshCandidateLimits::default();
    let plan = general_boolean_mesh_apply_plan(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .expect("read-only Apply plan");
    assert!(plan.complete);
    assert!(plan.binary32_candidate_checked);
    assert!(!plan.output_geometry_qualified);
    assert!(!plan.can_apply);

    let candidate = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .expect("candidate for Apply revalidation");
    let refusal = plan
        .validate(&left, &right, &candidate, limits.max_geometry_bytes)
        .expect_err("diagnostic plan must never authorize Apply");
    assert!(refusal.to_string().contains("diagnostic-only"));

    let mut tampered = candidate.clone();
    tampered.geometry_bytes = tampered.geometry_bytes.saturating_add(1);
    let drift = plan
        .validate(&left, &right, &tampered, limits.max_geometry_bytes)
        .expect_err("candidate drift must refuse before Apply");
    assert!(drift.to_string().contains("budget") || drift.to_string().contains("identity"));
}
