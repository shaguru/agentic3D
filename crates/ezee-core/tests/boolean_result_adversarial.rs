//! Independent public-API checks for the disposable f64 result prototype.

use ezee_core::{
    general_boolean_result, general_boolean_result_with_cancellation, GeneralBooleanOperand,
    GeneralBooleanResult, GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanResultVertexKind, Mesh,
};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

fn tetra(offset: f32, right: bool) -> Mesh {
    let positions = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name": if right {"right"} else {"left"},
        "vertices": positions.iter().enumerate().map(|(index,position)| json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces": faces.iter().enumerate().map(|(index,corners)| json!({"id":index+5,"vertices":corners,"material_slot": index + if right {10} else {0}})).collect::<Vec<_>>(),
        "uv0":{},"corner_normals":{},"next_component_id":9
    })).unwrap();
    for face in &mesh.faces {
        let uv = face
            .vertices
            .iter()
            .map(|id| {
                let point = mesh.vertex(*id).unwrap().position;
                [point[0], point[if right { 2 } else { 1 }]]
            })
            .collect();
        mesh.uv0.insert(face.id, uv);
    }
    mesh
}

fn evaluate(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
) -> GeneralBooleanResult {
    general_boolean_result(
        left,
        right,
        operation,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap()
}

#[test]
fn dyadic_tetrahedra_match_independent_half_space_volumes_and_difference_uv_winding() {
    let left = tetra(0.0, false);
    let right = tetra(0.25, true);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    for (operation, volume) in [
        (GeneralBooleanResultOperation::Union, 899.0 / 384.0),
        (GeneralBooleanResultOperation::Intersection, 125.0 / 384.0),
        (GeneralBooleanResultOperation::Difference, 129.0 / 128.0),
    ] {
        let result = evaluate(&left, &right, operation);
        assert!((result.signed_volume - volume).abs() < 1.0e-10);
        assert!(
            result.complete && result.closed_topology_checked && result.shell_containment_checked
        );
        assert!(!result.output_geometry_qualified);
        assert_eq!(result.shells.len(), 1);
        let mut reversed_tool = 0;
        for triangle in &result.triangles {
            let source = if triangle.operand == GeneralBooleanOperand::Left {
                &left
            } else {
                &right
            };
            assert_eq!(
                triangle.material_slot,
                source.face(triangle.source_face_id).unwrap().material_slot
            );
            assert_eq!(
                triangle.reversed,
                operation == GeneralBooleanResultOperation::Difference
                    && triangle.operand == GeneralBooleanOperand::Right
            );
            if triangle.reversed {
                reversed_tool += 1;
            }
            for (index, uv) in triangle.vertices.iter().zip(triangle.uv0.unwrap()) {
                let point = result.vertices[*index as usize].point;
                assert!((f64::from(uv[0]) - point[0]).abs() < 1.0e-6);
                let axis = if triangle.operand == GeneralBooleanOperand::Left {
                    1
                } else {
                    2
                };
                assert!((f64::from(uv[1]) - point[axis]).abs() < 1.0e-6);
            }
        }
        if operation == GeneralBooleanResultOperation::Difference {
            assert!(reversed_tool > 0);
        }
        assert_eq!(serde_json::to_vec(&left).unwrap(), before.0);
        assert_eq!(serde_json::to_vec(&right).unwrap(), before.1);
    }
}

#[test]
fn disconnected_source_ids_remain_operand_scoped_and_empty_intersection_is_explicit() {
    let left = tetra(0.0, false);
    let mut right = tetra(0.0, true);
    for vertex in &mut right.vertices {
        vertex.position[0] += 5.0;
    }
    let result = evaluate(&left, &right, GeneralBooleanResultOperation::Union);
    assert_eq!(result.shells.len(), 2);
    assert!((result.signed_volume - 8.0 / 3.0).abs() < 1.0e-10);
    let kinds = result
        .vertices
        .iter()
        .map(|vertex| vertex.kind)
        .collect::<BTreeSet<_>>();
    assert_eq!(kinds.len(), 8);
    assert!(kinds
        .iter()
        .all(|kind| matches!(kind, GeneralBooleanResultVertexKind::SourceCorner { .. })));
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let error = general_boolean_result(
        &left,
        &right,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("empty result"), "{error}");
    assert_eq!(serde_json::to_vec(&left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(&right).unwrap(), before.1);
}

#[test]
fn nested_difference_has_an_inward_cavity_and_consumed_difference_is_empty() {
    let outer = Mesh::cube("outer", 6.0).unwrap();
    let inner = Mesh::cube("inner", 2.0).unwrap();
    let result = evaluate(&outer, &inner, GeneralBooleanResultOperation::Difference);
    assert_eq!(result.shells.len(), 2);
    assert_eq!(
        result
            .shells
            .iter()
            .map(|shell| shell.containment_depth)
            .collect::<BTreeSet<_>>(),
        [0, 1].into_iter().collect()
    );
    assert!(result
        .shells
        .iter()
        .any(|shell| shell.containment_depth == 1 && !shell.outward && shell.signed_volume < 0.0));
    assert!((result.signed_volume - 208.0).abs() < 1.0e-10);
    let error = general_boolean_result(
        &inner,
        &outer,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("empty result"), "{error}");
}

#[test]
fn pre_cancel_and_cap_minus_one_fail_without_source_or_allocator_mutation() {
    let left = tetra(0.0, false);
    let right = tetra(0.25, true);
    let before = (
        serde_json::to_vec(&left).unwrap(),
        serde_json::to_vec(&right).unwrap(),
    );
    let token = AtomicBool::new(true);
    let error = general_boolean_result_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanResultLimits::default(),
        &token,
    )
    .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    let baseline = evaluate(&left, &right, GeneralBooleanResultOperation::Difference);
    let exact = GeneralBooleanResultLimits {
        max_fragment_classifications: baseline.decisions.len(),
        max_sample_triangle_tests: baseline.sample_triangle_tests,
        max_ray_triangle_tests: baseline.ray_triangle_tests,
        max_output_vertices: baseline.vertices.len(),
        max_output_triangles: baseline.triangles.len(),
        max_topology_tests: baseline.topology_tests,
        max_geometry_bytes: baseline.geometry_bytes,
        ..GeneralBooleanResultLimits::default()
    };
    assert_eq!(
        general_boolean_result(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            exact
        )
        .unwrap(),
        baseline
    );
    for limits in [
        GeneralBooleanResultLimits {
            max_fragment_classifications: exact.max_fragment_classifications - 1,
            ..exact
        },
        GeneralBooleanResultLimits {
            max_sample_triangle_tests: exact.max_sample_triangle_tests - 1,
            ..exact
        },
        GeneralBooleanResultLimits {
            max_ray_triangle_tests: exact.max_ray_triangle_tests - 1,
            ..exact
        },
        GeneralBooleanResultLimits {
            max_output_vertices: exact.max_output_vertices - 1,
            ..exact
        },
        GeneralBooleanResultLimits {
            max_output_triangles: exact.max_output_triangles - 1,
            ..exact
        },
        GeneralBooleanResultLimits {
            max_topology_tests: exact.max_topology_tests - 1,
            ..exact
        },
        GeneralBooleanResultLimits {
            max_geometry_bytes: exact.max_geometry_bytes - 1,
            ..exact
        },
    ] {
        assert!(general_boolean_result(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits
        )
        .unwrap_err()
        .to_string()
        .contains("limit exceeded"));
        assert_eq!(serde_json::to_vec(&left).unwrap(), before.0);
        assert_eq!(serde_json::to_vec(&right).unwrap(), before.1);
    }
}

#[test]
fn unchanged_persisted_ids_and_options_replay_result_bytes_after_storage_reorder() {
    let left = tetra(0.0, false);
    let right = tetra(0.25, true);
    let expected = evaluate(&left, &right, GeneralBooleanResultOperation::Difference);
    let mut reordered_left = left;
    let mut reordered_right = right;
    reordered_left.faces.reverse();
    reordered_left.vertices.reverse();
    reordered_right.faces.reverse();
    reordered_right.vertices.reverse();
    let actual = evaluate(
        &reordered_left,
        &reordered_right,
        GeneralBooleanResultOperation::Difference,
    );
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
}
