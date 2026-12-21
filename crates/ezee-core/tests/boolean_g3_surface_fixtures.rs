//! G3 surface qualification fixtures for scene-like Boolean results.
//!
//! These cases deliberately cover the shape families that determine whether a
//! disposable result can be trusted by a future scene modifier: rotated
//! transverse overlap, concavity, nested containment, disconnected shells, and
//! an invalid nested winding.  The current contract still returns a diagnostic
//! candidate only; every test keeps publication and mutation gates closed.

use ezee_core::{
    general_boolean_mesh_candidate, general_boolean_solid_qualification,
    GeneralBooleanMeshCandidate, GeneralBooleanMeshCandidateLimits, GeneralBooleanOperand,
    GeneralBooleanResultOperation, GeneralBooleanSolidLimits, Mesh,
};
use serde_json::json;
use std::collections::BTreeSet;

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

fn merge_meshes(left: &Mesh, right: &Mesh, reverse_right: bool) -> Mesh {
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
        let mut corners = face
            .vertices
            .iter()
            .map(|id| id.0 + offset)
            .collect::<Vec<_>>();
        if reverse_right {
            corners.reverse();
        }
        document["faces"]
            .as_array_mut()
            .expect("face array")
            .push(json!({
                "id": face.id.0 + offset,
                "vertices": corners,
            }));
    }
    document["next_component_id"] = (offset
        + right_document["next_component_id"]
            .as_u64()
            .expect("right allocator watermark"))
    .into();
    serde_json::from_value(document).expect("merged mesh deserializes")
}

/// Emit a closed boundary for a union of integer cells.  The L fixture is
/// concave, while keeping all coordinates exactly representable in binary32.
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
        .map(|(index, quad)| {
            json!({
                "id": points.len() as u64 + index as u64 + 1,
                "vertices": quad.map(|point| ids[&point]),
            })
        })
        .collect::<Vec<_>>();
    serde_json::from_value(json!({
        "name": "G3 concave integer-cell fixture",
        "vertices": vertices,
        "faces": faces,
        "next_component_id": points.len() as u64 + quads.len() as u64 + 1,
    }))
    .expect("polycube deserializes")
}

fn diagnostic_candidate(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
) -> GeneralBooleanMeshCandidate {
    let before = (
        serde_json::to_vec(left).unwrap(),
        serde_json::to_vec(right).unwrap(),
    );
    let candidate = general_boolean_mesh_candidate(
        left,
        right,
        operation,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap_or_else(|error| panic!("{operation:?} G3 fixture rejected: {error}"));
    assert_eq!(serde_json::to_vec(left).unwrap(), before.0);
    assert_eq!(serde_json::to_vec(right).unwrap(), before.1);
    assert!(candidate.complete);
    assert!(candidate.output_audit.complete);
    assert!(!candidate.output_geometry_qualified);
    assert!(!candidate.result.output_geometry_qualified);
    assert!(!candidate.output_audit.output_geometry_qualified);
    assert!(!candidate.output_audit.propagated_error_certified);
    candidate
}

#[test]
fn rotated_transverse_fixture_produces_repeatable_rounded_solid_geometry() {
    let left = Mesh::cube("G3 rotated target", 2.0).unwrap();
    let right = rotated_z(
        Mesh::cube("G3 rotated operand", 2.0).unwrap(),
        0.5,
        [0.75, 0.25, 0.25],
    );
    let first = diagnostic_candidate(&left, &right, GeneralBooleanResultOperation::Difference);
    let second = diagnostic_candidate(&left, &right, GeneralBooleanResultOperation::Difference);
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
    assert!((first.represented_solid.occupied_volume - 3.9700195638970843).abs() < 2.0e-6);
}

#[test]
fn concave_fixture_qualifies_separated_components_without_constructing_short_rays() {
    let left = polycube(&[[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
    let right = translated(
        Mesh::cube("G3 detached operand", 0.5).unwrap(),
        [4.0, 0.0, 0.0],
    );
    let qualification = general_boolean_solid_qualification(
        &left,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .expect("concave source remains a qualified solid");
    assert_eq!(qualification.shells.len(), 1);
    assert_eq!(qualification.occupied_volume, 3.0);
    let candidate = diagnostic_candidate(&left, &right, GeneralBooleanResultOperation::Union);
    assert!((candidate.represented_solid.occupied_volume - 3.125).abs() < 1.0e-10);
}

#[test]
fn nested_containment_fixture_reports_a_two_shell_cavity() {
    let outer = Mesh::cube("G3 outer shell", 4.0).unwrap();
    let inner = Mesh::cube("G3 inner shell", 1.0).unwrap();
    let candidate = diagnostic_candidate(&outer, &inner, GeneralBooleanResultOperation::Difference);
    assert_eq!(candidate.result.shells.len(), 2);
    assert!(candidate
        .result
        .shells
        .iter()
        .any(|shell| shell.containment_depth == 1 && !shell.outward));
    assert!(candidate.result.signed_volume > 0.0);
}

#[test]
fn disconnected_source_with_contained_operand_keeps_all_shell_evidence() {
    let left = merge_meshes(
        &Mesh::cube("G3 first component", 2.0).unwrap(),
        &translated(
            Mesh::cube("G3 second component", 2.0).unwrap(),
            [5.0, 0.0, 0.0],
        ),
        false,
    );
    let right = Mesh::cube("G3 contained operand", 1.0).unwrap();
    let candidate = diagnostic_candidate(&left, &right, GeneralBooleanResultOperation::Difference);
    assert_eq!(candidate.result.left_qualification.shells.len(), 2);
    assert!(candidate.result.shells.len() >= 2);
    assert!(candidate
        .result
        .shells
        .iter()
        .any(|shell| shell.containment_depth == 1));
}

#[test]
fn outward_nested_winding_is_refused_before_candidate_publication() {
    let outer = Mesh::cube("G3 invalid outer", 4.0).unwrap();
    let same_winding_inner = Mesh::cube("G3 invalid inner", 1.0).unwrap();
    let invalid_source = merge_meshes(&outer, &same_winding_inner, false);
    let error = general_boolean_mesh_candidate(
        &invalid_source,
        &Mesh::cube("G3 refusal operand", 0.5).unwrap(),
        GeneralBooleanResultOperation::Union,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .expect_err("same-winding nested shell must refuse");
    let message = error.to_string();
    assert!(
        message.contains("winding") || message.contains("containment"),
        "unexpected refusal: {message}"
    );
}
