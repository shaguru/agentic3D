//! Boundary controls from independent output review.

use ezee_core::{
    general_boolean_output_budget, general_boolean_output_graph_audit, ComponentId,
    GeneralBooleanOperand, GeneralBooleanOutputBudget, GeneralBooleanOutputLimits,
    GeneralBooleanResultTriangle, GeneralBooleanResultVertex, GeneralBooleanResultVertexKind, Mesh,
};

fn tetra() -> (
    Vec<GeneralBooleanResultVertex>,
    Vec<GeneralBooleanResultTriangle>,
) {
    let vertices = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [0.0, 2.0, 0.0],
        [0.0, 0.0, 2.0],
    ]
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
    let triangles = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]
        .into_iter()
        .enumerate()
        .map(|(index, vertices)| GeneralBooleanResultTriangle {
            vertices,
            operand: GeneralBooleanOperand::Left,
            source_face_id: ComponentId(index as u64 + 5),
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

fn budget() -> GeneralBooleanOutputBudget {
    let source = Mesh::cube("review budget reference", 4.0).unwrap();
    general_boolean_output_budget(&source, &source).unwrap()
}

fn set_budget_field(value: &mut GeneralBooleanOutputBudget, field: usize, number: f64) {
    match field {
        0 => value.source_scale = number,
        1 => value.coordinate_magnitude = number,
        2 => value.max_f32_spacing = number,
        3 => value.error_budget = number,
        4 => value.min_feature_gap = number,
        5 => value.merge_guard = number,
        6 => value.construction_allowance = number,
        _ => panic!("unknown budget field"),
    }
}

#[test]
fn nonfinite_and_nonpositive_thresholds_cannot_authorize_graph_audit() {
    let (vertices, triangles) = tetra();
    let original = serde_json::to_vec(&(&vertices, &triangles)).unwrap();
    let accepted = general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        budget(),
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();
    assert!(!accepted.provenance_checked);
    assert!(!accepted.output_geometry_qualified);
    for field in 0..7 {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let mut limits = budget();
            set_budget_field(&mut limits, field, invalid);
            let error = general_boolean_output_graph_audit(
                &vertices,
                &triangles,
                limits,
                GeneralBooleanOutputLimits::default(),
            )
            .unwrap_err();
            assert!(
                error.to_string().contains("budget"),
                "field={field}: {error}"
            );
        }
    }
    // Geometric thresholds have to be positive. An exact zero construction
    // error is a separate policy and is not assumed invalid by this control.
    for field in 0..6 {
        let mut limits = budget();
        set_budget_field(&mut limits, field, 0.0);
        assert!(general_boolean_output_graph_audit(
            &vertices,
            &triangles,
            limits,
            GeneralBooleanOutputLimits::default(),
        )
        .is_err());
    }
    assert_eq!(
        serde_json::to_vec(&(&vertices, &triangles)).unwrap(),
        original
    );
}

#[test]
fn conflicting_symbolic_keys_and_zero_source_ids_reject_before_geometry_authority() {
    let (vertices, triangles) = tetra();
    let mut duplicate = vertices.clone();
    duplicate[1].kind = duplicate[0].kind;
    let error = general_boolean_output_graph_audit(
        &duplicate,
        &triangles,
        budget(),
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("symbolic"));

    let mut zero = vertices;
    zero[1].kind = GeneralBooleanResultVertexKind::SourceCorner {
        operand: GeneralBooleanOperand::Right,
        id: ComponentId(0),
    };
    let error = general_boolean_output_graph_audit(
        &zero,
        &triangles,
        budget(),
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("positive"));
}

fn raw_budget_mesh(values: &[[f32; 3]]) -> Mesh {
    let mut mesh = Mesh::cube("raw spacing-only reference", 1.0).unwrap();
    for (index, vertex) in mesh.vertices.iter_mut().enumerate() {
        vertex.position = values[index % values.len()];
    }
    mesh
}

#[test]
fn both_f32_extrema_use_their_finite_neighbor_spacing() {
    // Binary32 has 24 significand bits. At the largest finite exponent the
    // finite-neighbor spacing is exactly 2^(127-23), independently of sign.
    let expected = 2.0_f64.powi(104);
    for extreme in [f32::MAX, f32::MIN] {
        let source = raw_budget_mesh(&[[extreme, 0.0, 0.0], [0.0; 3]]);
        let before = serde_json::to_vec(&source).unwrap();
        let output = general_boolean_output_budget(&source, &source).unwrap();
        assert_eq!(output.max_f32_spacing, expected);
        assert!(output.error_budget.is_finite() && output.error_budget > expected);
        assert!(output.min_feature_gap.is_finite());
        assert_eq!(serde_json::to_vec(&source).unwrap(), before);
    }
}

#[test]
fn signed_zero_and_subnormals_keep_minimum_binary32_spacing() {
    let expected = 2.0_f64.powi(-149);
    for points in [
        vec![[0.0, -0.0, 0.0]],
        vec![[f32::from_bits(1), -f32::from_bits(1), 0.0]],
    ] {
        let source = raw_budget_mesh(&points);
        let output = general_boolean_output_budget(&source, &source).unwrap();
        assert_eq!(output.max_f32_spacing, expected);
        assert!(output.source_scale >= expected);
        assert!(output.error_budget.is_finite() && output.error_budget >= 2.0 * expected);
    }
}

#[test]
fn exact_source_corners_do_not_pay_constructed_event_displacement_allowance() {
    let side = 2.0_f32.powi(-12);
    let source = Mesh::cube("small exact source reference", side).unwrap();
    let thresholds = general_boolean_output_budget(&source, &source).unwrap();
    assert!(thresholds.construction_allowance > thresholds.error_budget);
    let (mut vertices, triangles) = tetra();
    for vertex in &mut vertices {
        vertex.point = vertex
            .point
            .map(|coordinate| coordinate * f64::from(side) * 0.5);
        assert_eq!(
            vertex.point.map(|coordinate| f64::from(coordinate as f32)),
            vertex.point
        );
    }
    let audit = general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        thresholds,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap();
    assert_eq!(audit.max_roundtrip_error, 0.0);
    assert!(!audit.provenance_checked);
    assert!(!audit.output_geometry_qualified);

    // Geometry alone cannot claim that an event had exact source coordinates.
    // The same point marked as constructed must retain the declared allowance.
    vertices[0].kind = GeneralBooleanResultVertexKind::Event(0);
    let error = general_boolean_output_graph_audit(
        &vertices,
        &triangles,
        thresholds,
        GeneralBooleanOutputLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("construction allowance"));
}
