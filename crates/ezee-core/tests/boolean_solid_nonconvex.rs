//! Independent polycube oracles for nonconvex and genus-one source shells.
//! Boundary quads are emitted from integer cells rather than a Boolean kernel.
use ezee_core::{
    general_boolean_solid_qualification, GeneralBooleanOperand, GeneralBooleanSolidLimits,
    GeneralBooleanSolidQualification, Mesh,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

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
        .collect::<BTreeMap<_, _>>();
    let vertices = points
        .iter()
        .map(|point| json!({"id":ids[point],"position":point.map(|x| x as f32)}))
        .collect::<Vec<_>>();
    let faces = quads
        .iter()
        .enumerate()
        .map(|(index, quad)| {
            json!({"id":points.len() as u64 + index as u64 + 1,
                   "vertices":quad.map(|point| ids[&point])})
        })
        .collect::<Vec<_>>();
    serde_json::from_value(json!({
        "name":"analytic integer-cell boundary", "vertices":vertices, "faces":faces,
        "next_component_id":points.len() as u64 + quads.len() as u64 + 1
    }))
    .unwrap()
}

fn add_cube(source: &Mesh, center: [f32; 3], inward: bool) -> Mesh {
    let mut document = serde_json::to_value(source).unwrap();
    let cube = polycube(&[[0, 0, 0]]);
    let offset = document["next_component_id"].as_u64().unwrap();
    for vertex in &cube.vertices {
        let position = std::array::from_fn::<_, 3, _>(|axis| {
            center[axis] + (vertex.position[axis] - 0.5) * 0.25
        });
        document["vertices"].as_array_mut().unwrap().push(json!({
            "id":vertex.id.0 + offset, "position":position
        }));
    }
    for face in &cube.faces {
        let mut corners = face
            .vertices
            .iter()
            .map(|id| id.0 + offset)
            .collect::<Vec<_>>();
        if inward {
            corners.reverse();
        }
        document["faces"].as_array_mut().unwrap().push(json!({
            "id":face.id.0 + offset,"vertices":corners
        }));
    }
    document["next_component_id"] = (offset + 15).into();
    serde_json::from_value(document).unwrap()
}

fn qualify(mesh: &Mesh) -> GeneralBooleanSolidQualification {
    general_boolean_solid_qualification(
        mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .unwrap()
}

fn assert_depths_and_volume(mesh: &Mesh, expected_volume: f64) {
    let before = serde_json::to_vec(mesh).unwrap();
    let result = qualify(mesh);
    assert_eq!(result.shells.len(), 3);
    let mut depths = result
        .shells
        .iter()
        .map(|shell| shell.containment_depth)
        .collect::<Vec<_>>();
    depths.sort_unstable();
    assert_eq!(depths, [0, 0, 1]);
    assert_eq!(
        result.shells.iter().filter(|shell| shell.outward).count(),
        2
    );
    assert!((result.occupied_volume - expected_volume).abs() < 1.0e-10);
    let cavity = result
        .shells
        .iter()
        .find(|shell| shell.containment_depth == 1)
        .unwrap();
    assert!(!cavity.outward);
    assert_eq!(cavity.signed_volume, -1.0 / 64.0);
    assert_eq!(cavity.parent_shell, Some(0));
    let mut reordered = mesh.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    assert_eq!(result, qualify(&reordered));
    assert_eq!(serde_json::to_vec(mesh).unwrap(), before);
}

#[test]
fn concave_l_shell_distinguishes_a_cavity_from_its_empty_notch() {
    let base = polycube(&[[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
    assert_eq!(qualify(&base).occupied_volume, 3.0);
    let with_cavity = add_cube(&base, [0.5, 0.5, 0.5], true);
    // The second small solid is in the missing cell, inside the L's AABB.
    let combined = add_cube(&with_cavity, [1.5, 1.5, 0.5], false);
    assert_depths_and_volume(&combined, 3.0);
}

fn square_ring() -> Mesh {
    let cells = (0..3)
        .flat_map(|x| (0..3).map(move |y| [x, y, 0]))
        .filter(|point| point != &[1, 1, 0])
        .collect::<Vec<_>>();
    polycube(&cells)
}

#[test]
fn genus_one_shell_distinguishes_its_through_hole_and_an_internal_cavity() {
    let ring = square_ring();
    let edges = ring
        .faces
        .iter()
        .flat_map(|face| {
            (0..face.vertices.len()).map(move |index| {
                let a = face.vertices[index];
                let b = face.vertices[(index + 1) % face.vertices.len()];
                (a.min(b), a.max(b))
            })
        })
        .collect::<BTreeSet<_>>();
    // Euler characteristic 0 independently certifies this closed boundary's
    // genus-one inventory; its occupied cell volume is 8.
    assert_eq!(ring.vertices.len() + ring.faces.len(), edges.len());
    let outer = qualify(&ring);
    assert_eq!(outer.shells.len(), 1);
    assert_eq!(outer.occupied_volume, 8.0);
    let cavity = add_cube(&ring, [0.5, 0.5, 0.5], true);
    let combined = add_cube(&cavity, [1.5, 1.5, 0.5], false);
    assert_depths_and_volume(&combined, 8.0);
}

#[test]
fn sheared_genus_one_containment_preserves_analytic_cell_volume() {
    let cavity = add_cube(&square_ring(), [0.5, 0.5, 0.5], true);
    let mut mesh = add_cube(&cavity, [1.5, 1.5, 0.5], false);
    // An exact binary32 affine transform with determinant +1, including
    // translation, changes neither membership nor analytic occupied volume.
    for vertex in &mut mesh.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [x + 0.25 * y + 5.0, y + 0.5 * z - 3.0, z + 2.0];
    }
    assert_depths_and_volume(&mesh, 8.0);
}

#[test]
fn inward_shell_in_a_through_hole_is_rejected_atomically() {
    let mesh = add_cube(&square_ring(), [1.5, 1.5, 0.5], true);
    let before = serde_json::to_vec(&mesh).unwrap();
    let error = general_boolean_solid_qualification(
        &mesh,
        GeneralBooleanOperand::Left,
        GeneralBooleanSolidLimits::default(),
    )
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("winding disagrees with containment depth 0"));
    assert_eq!(serde_json::to_vec(&mesh).unwrap(), before);
}
