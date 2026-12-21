//! Cross-layer qualification matrix for the current generalized Boolean boundary.
//!
//! The matrix joins the predicate/contact ledger, construction-event ledger,
//! result propagation, represented-output audit, and disposable Apply plan.
//! It records what is complete at each layer while asserting that no current
//! diagnostic artifact can publish geometry or mutate a scene.

use ezee_core::{
    general_boolean_intersection_ledger, general_boolean_ledger, general_boolean_mesh_apply_plan,
    general_boolean_mesh_candidate, general_boolean_output_audit, general_boolean_result,
    general_boolean_source_audit, GeneralBooleanEventLimits, GeneralBooleanLimits,
    GeneralBooleanMeshApplyPlan, GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand,
    GeneralBooleanOutputLimits, GeneralBooleanPairClass, GeneralBooleanResultLimits,
    GeneralBooleanResultOperation, GeneralBooleanSourceAuditLimits,
    GeneralBooleanSourceAuditPolicy, Mesh,
};
const OPERATIONS: [GeneralBooleanResultOperation; 3] = [
    GeneralBooleanResultOperation::Union,
    GeneralBooleanResultOperation::Intersection,
    GeneralBooleanResultOperation::Difference,
];

fn tetrahedron(name: &str, side: f32, offset: [f32; 3]) -> Mesh {
    let [x, y, z] = offset;
    let points = [
        [x, y, z],
        [x + side, y, z],
        [x, y + side, z],
        [x, y, z + side],
    ];
    let faces = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    serde_json::from_value(serde_json::json!({
        "name": name,
        "vertices": points.iter().enumerate().map(|(index, position)| serde_json::json!({
            "id": index + 1,
            "position": position,
        })).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index, vertices)| serde_json::json!({
            "id": index + 5,
            "vertices": vertices.map(|vertex| vertex + 1),
        })).collect::<Vec<_>>(),
        "next_component_id": 9,
    }))
    .expect("tetrahedron fixture deserializes")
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

fn assert_finite_output_audit(audit: &ezee_core::GeneralBooleanOutputAudit) {
    assert!(audit.complete);
    assert!(audit.f64_finite_checked);
    assert!(audit.f64_topology_checked);
    assert!(audit.f64_embedding_checked);
    assert!(audit.f32_finite_checked);
    assert!(audit.f32_roundtrip_checked);
    assert!(audit.roundtrip_interval_checked);
    assert!(audit.vertex_separation_interval_checked);
    assert!(audit.triangle_altitude_interval_checked);
    assert!(audit.f32_topology_checked);
    assert!(audit.feature_separation_checked);
    assert!(audit.max_roundtrip_error.is_finite());
    assert!(audit.max_roundtrip_interval_bound.is_finite());
    assert!(audit.min_vertex_separation_lower_bound.is_finite());
    assert!(audit.max_vertex_separation_interval_width.is_finite());
    assert!(audit.min_triangle_altitude_lower_bound.is_finite());
    assert!(audit.max_triangle_altitude_interval_width.is_finite());
    assert!(audit.min_triangle_orientation_lower_bound.is_finite());
    assert!(!audit.propagated_error_certified);
    assert!(!audit.output_geometry_qualified);
}

#[test]
fn contact_and_construction_matrix_preserves_every_declared_class() {
    let cube = Mesh::cube("matrix cube", 2.0).expect("cube fixture");
    let disjoint = translated(cube.clone(), [4.0, 0.0, 0.0]);
    let rotated = rotated_z(cube.clone(), 0.5, [0.75, 0.25, 0.25]);
    let tangent = translated(cube.clone(), [2.0, 0.0, 0.0]);

    let disjoint_ledger = general_boolean_ledger(&cube, &disjoint, GeneralBooleanLimits::default())
        .expect("disjoint ledger");
    assert!(disjoint_ledger.pairs.is_empty());
    assert_eq!(disjoint_ledger.event_count, 0);

    let rotated_ledger = general_boolean_ledger(&cube, &rotated, GeneralBooleanLimits::default())
        .expect("rotated ledger");
    let rotated_classes = rotated_ledger
        .pairs
        .iter()
        .map(|pair| pair.class)
        .collect::<Vec<_>>();
    assert!(rotated_classes.contains(&GeneralBooleanPairClass::Transverse));
    assert!(rotated_classes.contains(&GeneralBooleanPairClass::Disjoint));

    let coplanar_ledger = general_boolean_ledger(&cube, &cube, GeneralBooleanLimits::default())
        .expect("coplanar ledger");
    let coplanar_classes = coplanar_ledger
        .pairs
        .iter()
        .map(|pair| pair.class)
        .collect::<Vec<_>>();
    assert!(coplanar_classes.contains(&GeneralBooleanPairClass::CoplanarOverlap));
    assert!(coplanar_classes.contains(&GeneralBooleanPairClass::Tangent));
    assert!(!coplanar_classes.contains(&GeneralBooleanPairClass::Transverse));

    let tangent_ledger = general_boolean_ledger(&cube, &tangent, GeneralBooleanLimits::default())
        .expect("tangent ledger");
    assert!(tangent_ledger
        .pairs
        .iter()
        .all(|pair| pair.class != GeneralBooleanPairClass::Transverse));

    let left = tetrahedron("matrix left", 2.0, [0.0; 3]);
    let right = tetrahedron("matrix right", 2.0, [0.35; 3]);
    let events = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .expect("transverse event ledger");
    assert!(events.complete);
    assert!(events.transverse_pairs > 0);
    assert_eq!(events.segments.len(), events.transverse_pairs);
    assert!(events.events.iter().all(|event| {
        let [lower, upper] = event.construction_error_interval;
        lower.is_finite()
            && upper.is_finite()
            && lower >= 0.0
            && lower <= upper
            && event.construction_error.is_finite()
    }));
    let repeated = general_boolean_intersection_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
    )
    .expect("repeat event ledger");
    assert_eq!(events, repeated);
}

#[test]
fn result_output_and_apply_matrix_keeps_all_publication_gates_closed() {
    let left = tetrahedron("matrix result left", 2.0, [0.0; 3]);
    let right = tetrahedron("matrix result right", 2.0, [0.25; 3]);
    let source_before = serde_json::to_vec(&(&left, &right)).expect("source serialization");

    for operation in OPERATIONS {
        let result = general_boolean_result(
            &left,
            &right,
            operation,
            GeneralBooleanResultLimits::default(),
        )
        .expect("bounded result matrix case");
        assert!(result.complete);
        assert_eq!(result.operation, operation);
        assert!(result.propagated_error_checked);
        assert!(result.propagated_error_bound.is_finite());
        assert!(!result.output_geometry_qualified);

        let audit = general_boolean_output_audit(
            &left,
            &right,
            &result,
            GeneralBooleanOutputLimits::default(),
        )
        .expect("source-bound output audit");
        assert_finite_output_audit(&audit);
    }

    let candidate = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect("disposable candidate matrix case");
    assert!(candidate.complete);
    assert!(candidate.binary32_candidate_checked);
    assert!(!candidate.output_geometry_qualified);
    assert_finite_output_audit(&candidate.output_audit);

    let plan = general_boolean_mesh_apply_plan(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect("read-only apply plan matrix case");
    assert_apply_plan_closed(&plan);
    assert_eq!(
        serde_json::to_vec(&(&left, &right)).expect("source serialization"),
        source_before
    );
}

fn assert_apply_plan_closed(plan: &GeneralBooleanMeshApplyPlan) {
    assert!(plan.complete);
    assert!(plan.binary32_candidate_checked);
    assert!(!plan.propagated_error_certified);
    assert!(!plan.output_geometry_qualified);
    assert!(!plan.can_apply);
}

#[test]
fn qualification_matrix_records_source_audit_and_malformed_refusal() {
    let clean = Mesh::cube("matrix clean", 2.0).expect("clean cube");
    let audit = general_boolean_source_audit(
        &clean,
        GeneralBooleanOperand::Left,
        GeneralBooleanSourceAuditLimits::default(),
        GeneralBooleanSourceAuditPolicy::ReportFindings,
    )
    .expect("clean source audit");
    assert!(audit.complete);
    assert!(audit.no_self_intersections_found);
    assert!(!audit.shell_containment_checked);

    let right = translated(clean.clone(), [4.0, 0.0, 0.0]);
    let right_before = serde_json::to_vec(&right).expect("right source serialization");
    let mut malformed = clean.clone();
    malformed.vertices[0].position[0] = f32::NAN;
    for operation in OPERATIONS {
        let error = general_boolean_result(
            &malformed,
            &right,
            operation,
            GeneralBooleanResultLimits::default(),
        )
        .expect_err("non-finite source must refuse every operation");
        assert!(!error.to_string().is_empty());
    }
    assert!(malformed.vertices[0].position[0].is_nan());
    assert_eq!(
        serde_json::to_vec(&right).expect("right source serialization"),
        right_before
    );
}
