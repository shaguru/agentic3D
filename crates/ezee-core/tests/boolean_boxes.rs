use ezee_core::{
    boolean_axis_aligned_boxes, BooleanBoxOperation as Operation, BooleanOperandSide, ComponentId,
    Mesh,
};
use std::collections::{BTreeMap, BTreeSet};

fn box_mesh(name: &str, min: [f32; 3], max: [f32; 3]) -> Mesh {
    let mut mesh = Mesh::cube(name, 2.0).unwrap();
    for vertex in &mut mesh.vertices {
        for axis in 0..3 {
            vertex.position[axis] = if vertex.position[axis] < 0.0 {
                min[axis]
            } else {
                max[axis]
            };
        }
    }
    mesh.validate().unwrap();
    mesh
}

// Independent closed-surface oracle: derive edge incidence and volume from
// persisted polygon records without calling the production Boolean summary.
fn assert_closed(mesh: &Mesh, expected_volume: f64) {
    let points: BTreeMap<_, _> = mesh
        .vertices
        .iter()
        .map(|v| (v.id, v.position.map(f64::from)))
        .collect();
    let mut uses = BTreeMap::<(ComponentId, ComponentId), Vec<bool>>::new();
    let origin = points.values().next().copied().unwrap();
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let mut volume = 0.0;
    for face in &mesh.faces {
        for index in 0..face.vertices.len() {
            let a = face.vertices[index];
            let b = face.vertices[(index + 1) % face.vertices.len()];
            uses.entry((a.min(b), a.max(b))).or_default().push(a < b);
        }
        let a = sub(points[&face.vertices[0]], origin);
        for index in 1..face.vertices.len() - 1 {
            let b = sub(points[&face.vertices[index]], origin);
            let c = sub(points[&face.vertices[index + 1]], origin);
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
        }
    }
    assert!(uses
        .values()
        .all(|directions| directions.len() == 2 && directions[0] != directions[1]));
    assert!(
        (volume - expected_volume).abs() < 1.0e-7 * expected_volume.max(1.0),
        "volume {volume} != {expected_volume}"
    );
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
}

#[test]
fn transverse_boxes_obey_all_volume_identities_and_repeat_deterministically() {
    let left = box_mesh("left", [-1.0; 3], [1.0; 3]);
    let right = box_mesh("right", [0.0, -0.5, -0.25], [2.0, 1.5, 1.75]);
    let overlap = 1.0 * 1.5 * 1.25;
    for (operation, expected) in [
        (Operation::Union, 16.0 - overlap),
        (Operation::Intersection, overlap),
        (Operation::Difference, 8.0 - overlap),
    ] {
        let first = boolean_axis_aligned_boxes(&left, &right, operation).unwrap();
        let second = boolean_axis_aligned_boxes(&left, &right, operation).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        let restored: ezee_core::BooleanBoxResult =
            serde_json::from_slice(&serde_json::to_vec(&first).unwrap()).unwrap();
        assert_eq!(restored, first);
        assert_closed(&first.mesh, expected);
        assert_eq!(first.face_sources.len(), first.mesh.faces.len());
        assert!(first.mesh.vertices.iter().all(|v| v.id.0 >= 15));
    }
    let difference = boolean_axis_aligned_boxes(&right, &left, Operation::Difference).unwrap();
    assert_closed(&difference.mesh, 8.0 - overlap);
}

#[test]
fn nested_difference_builds_a_closed_cavity_and_empty_results_are_explicit_errors() {
    let outer = box_mesh("outer", [-2.0; 3], [2.0; 3]);
    let inner = box_mesh("inner", [-1.0; 3], [1.0; 3]);
    let result = boolean_axis_aligned_boxes(&outer, &inner, Operation::Difference).unwrap();
    assert_closed(&result.mesh, 56.0);
    let stats = result.mesh.validate().unwrap();
    assert_eq!(
        (stats.vertices, stats.edges, stats.faces, stats.triangles),
        (64, 120, 60, 120)
    );
    let cut_sources: Vec<_> = result
        .face_sources
        .values()
        .filter(|s| s.operand == BooleanOperandSide::Right)
        .collect();
    assert_eq!(cut_sources.len(), 6);
    assert!(cut_sources.iter().all(|s| s.reversed));
    assert_closed(
        &boolean_axis_aligned_boxes(&outer, &inner, Operation::Union)
            .unwrap()
            .mesh,
        64.0,
    );
    assert_closed(
        &boolean_axis_aligned_boxes(&outer, &inner, Operation::Intersection)
            .unwrap()
            .mesh,
        8.0,
    );
    let error = boolean_axis_aligned_boxes(&inner, &outer, Operation::Difference).unwrap_err();
    assert!(error.to_string().contains("empty result"));
}

#[test]
fn coincident_boxes_disjoint_boxes_and_split_difference_have_explicit_semantics() {
    let left = box_mesh("left", [-1.0; 3], [1.0; 3]);
    for operation in [Operation::Union, Operation::Intersection] {
        assert_closed(
            &boolean_axis_aligned_boxes(&left, &left, operation)
                .unwrap()
                .mesh,
            8.0,
        );
    }
    assert!(
        boolean_axis_aligned_boxes(&left, &left, Operation::Difference)
            .unwrap_err()
            .to_string()
            .contains("empty result")
    );
    let far = box_mesh("far", [3.0, -1.0, -1.0], [5.0, 1.0, 1.0]);
    assert_closed(
        &boolean_axis_aligned_boxes(&left, &far, Operation::Union)
            .unwrap()
            .mesh,
        16.0,
    );
    assert_closed(
        &boolean_axis_aligned_boxes(&left, &far, Operation::Difference)
            .unwrap()
            .mesh,
        8.0,
    );
    assert!(
        boolean_axis_aligned_boxes(&left, &far, Operation::Intersection)
            .unwrap_err()
            .to_string()
            .contains("empty result")
    );
    let through = box_mesh("through", [-0.5, -2.0, -2.0], [0.5, 2.0, 2.0]);
    assert_closed(
        &boolean_axis_aligned_boxes(&left, &through, Operation::Difference)
            .unwrap()
            .mesh,
        4.0,
    );
}

#[test]
fn every_face_retains_material_uv_provenance_and_clears_stale_corner_normals() {
    let mut left = box_mesh("left", [-1.0; 3], [1.0; 3]);
    let mut right = box_mesh("right", [0.0, -1.0, -1.0], [2.0, 1.0, 1.0]);
    for (mesh, slot) in [(&mut left, 3), (&mut right, 7)] {
        let positions: BTreeMap<_, _> = mesh.vertices.iter().map(|v| (v.id, v.position)).collect();
        for face in &mut mesh.faces {
            face.material_slot = Some(slot);
            mesh.uv0.insert(
                face.id,
                face.vertices
                    .iter()
                    .map(|id| {
                        let p = positions[id];
                        [p[0] + 2.0 * p[1], p[2] - p[1]]
                    })
                    .collect(),
            );
        }
        mesh.weighted_normals().unwrap();
    }
    let before_left = serde_json::to_vec(&left).unwrap();
    let before_right = serde_json::to_vec(&right).unwrap();
    for operation in [
        Operation::Union,
        Operation::Intersection,
        Operation::Difference,
    ] {
        let result = boolean_axis_aligned_boxes(&left, &right, operation).unwrap();
        assert!(result.corner_normals_cleared);
        assert!(result.mesh.corner_normals.is_empty());
        for face in &result.mesh.faces {
            let source = result.face_sources[&face.id];
            assert_eq!(
                face.material_slot,
                Some(if source.operand == BooleanOperandSide::Left {
                    3
                } else {
                    7
                })
            );
            for (id, uv) in face.vertices.iter().zip(&result.mesh.uv0[&face.id]) {
                let p = result.mesh.vertex(*id).unwrap().position;
                assert_eq!(*uv, [p[0] + 2.0 * p[1], p[2] - p[1]]);
            }
            if operation == Operation::Difference && source.operand == BooleanOperandSide::Right {
                assert!(source.reversed);
            }
        }
    }
    assert_eq!(serde_json::to_vec(&left).unwrap(), before_left);
    assert_eq!(serde_json::to_vec(&right).unwrap(), before_right);
}

#[test]
fn sparse_reordered_ids_preserve_geometry_and_deterministic_output() {
    let left = box_mesh("left", [-1.0; 3], [1.0; 3]);
    let right = box_mesh("right", [0.0, -0.5, -0.25], [2.0, 1.5, 1.75]);
    let mut shuffled = serde_json::to_value(&left).unwrap();
    let remap = |value: &mut serde_json::Value| {
        *value = (value.as_u64().unwrap() * 37 + 100).into();
    };
    for vertex in shuffled["vertices"].as_array_mut().unwrap() {
        remap(&mut vertex["id"]);
    }
    for face in shuffled["faces"].as_array_mut().unwrap() {
        remap(&mut face["id"]);
        for id in face["vertices"].as_array_mut().unwrap() {
            remap(id);
        }
    }
    shuffled["next_component_id"] = 1000.into();
    shuffled["vertices"].as_array_mut().unwrap().reverse();
    shuffled["faces"].as_array_mut().unwrap().reverse();
    let shuffled: Mesh = serde_json::from_value(shuffled).unwrap();
    let result = boolean_axis_aligned_boxes(&shuffled, &right, Operation::Difference).unwrap();
    assert_closed(&result.mesh, 8.0 - 1.0 * 1.5 * 1.25);
    assert!(result.mesh.vertices.iter().all(|v| v.id.0 >= 1000));
    let ids: BTreeSet<_> = result
        .mesh
        .vertices
        .iter()
        .map(|v| v.id)
        .chain(result.mesh.faces.iter().map(|f| f.id))
        .collect();
    assert_eq!(
        ids.len(),
        result.mesh.vertices.len() + result.mesh.faces.len()
    );
    let mut reordered = shuffled.clone();
    reordered.vertices.reverse();
    reordered.faces.reverse();
    assert_eq!(
        result,
        boolean_axis_aligned_boxes(&reordered, &right, Operation::Difference).unwrap()
    );
}

#[test]
fn unsupported_shapes_contacts_and_allocator_exhaustion_reject_without_mutation() {
    let left = box_mesh("left", [-1.0; 3], [1.0; 3]);
    for offset in [
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [2.0, 2.0, 2.0],
        [1.999999, 0.0, 0.0],
    ] {
        let right = box_mesh(
            "contact",
            [-1.0 + offset[0], -1.0 + offset[1], -1.0 + offset[2]],
            [1.0 + offset[0], 1.0 + offset[1], 1.0 + offset[2]],
        );
        let a = serde_json::to_vec(&left).unwrap();
        let b = serde_json::to_vec(&right).unwrap();
        assert!(boolean_axis_aligned_boxes(&left, &right, Operation::Union).is_err());
        assert_eq!(serde_json::to_vec(&left).unwrap(), a);
        assert_eq!(serde_json::to_vec(&right).unwrap(), b);
    }
    let right = box_mesh("right", [0.0, -1.0, -1.0], [2.0, 1.0, 1.0]);
    let mut rotated = left.clone();
    for vertex in &mut rotated.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [
            (x - y) * std::f32::consts::FRAC_1_SQRT_2,
            (x + y) * std::f32::consts::FRAC_1_SQRT_2,
            z,
        ];
    }
    assert!(boolean_axis_aligned_boxes(&rotated, &right, Operation::Intersection).is_err());
    let mut high = serde_json::to_value(&left).unwrap();
    high["next_component_id"] = (u64::MAX - 1).into();
    let high: Mesh = serde_json::from_value(high).unwrap();
    let before = serde_json::to_vec(&high).unwrap();
    let error = boolean_axis_aligned_boxes(&high, &right, Operation::Intersection).unwrap_err();
    assert!(error.to_string().contains("component ID space exhausted"));
    assert_eq!(serde_json::to_vec(&high).unwrap(), before);
}

#[test]
fn bounded_offset_sweep_matches_analytic_volume_and_closed_incidence() {
    let left = box_mesh("left", [-1.0; 3], [1.0; 3]);
    for x in [-1.5_f32, -0.5, 0.0, 0.5, 1.5] {
        for y in [-1.5_f32, -0.5, 0.0, 0.5, 1.5] {
            for z in [-1.5_f32, -0.5, 0.0, 0.5, 1.5] {
                let right = box_mesh(
                    "right",
                    [x - 1.0, y - 1.0, z - 1.0],
                    [x + 1.0, y + 1.0, z + 1.0],
                );
                let overlap = f64::from((2.0 - x.abs()) * (2.0 - y.abs()) * (2.0 - z.abs()));
                for (operation, volume) in [
                    (Operation::Union, 16.0 - overlap),
                    (Operation::Intersection, overlap),
                    (Operation::Difference, 8.0 - overlap),
                ] {
                    let result = boolean_axis_aligned_boxes(&left, &right, operation);
                    if volume == 0.0 {
                        assert!(result.unwrap_err().to_string().contains("empty result"));
                    } else {
                        assert_closed(&result.unwrap().mesh, volume);
                    }
                }
            }
        }
    }
}
