//! Independent Cartesian AABB oracle for the accelerated cross-source ledger.
use ezee_core::{general_boolean_ledger, GeneralBooleanLimits, Mesh};
use serde_json::json;
use std::collections::BTreeMap;

fn boxes(centers: &[[f32; 3]]) -> Mesh {
    let template = serde_json::to_value(Mesh::cube("template", 2.0).unwrap()).unwrap();
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for (index, center) in centers.iter().enumerate() {
        let offset = index as u64 * 32;
        for vertex in template["vertices"].as_array().unwrap() {
            let mut vertex = vertex.clone();
            vertex["id"] = (vertex["id"].as_u64().unwrap() + offset).into();
            for (axis, delta) in center.iter().enumerate() {
                vertex["position"][axis] =
                    ((vertex["position"][axis].as_f64().unwrap() as f32 + delta) as f64).into();
            }
            vertices.push(vertex);
        }
        for face in template["faces"].as_array().unwrap() {
            let mut face = face.clone();
            face["id"] = (face["id"].as_u64().unwrap() + offset).into();
            for id in face["vertices"].as_array_mut().unwrap() {
                *id = (id.as_u64().unwrap() + offset).into();
            }
            faces.push(face);
        }
    }
    serde_json::from_value(json!({
        "name":"analytic closed boxes", "vertices":vertices, "faces":faces,
        "next_component_id": centers.len() as u64 * 32 + 1
    }))
    .unwrap()
}

fn raw_bounds(mesh: &Mesh) -> Vec<[[f64; 3]; 2]> {
    let points = mesh
        .vertices
        .iter()
        .map(|vertex| (vertex.id, vertex.position.map(f64::from)))
        .collect::<BTreeMap<_, _>>();
    let mut faces = mesh.faces.iter().collect::<Vec<_>>();
    faces.sort_by_key(|face| face.id);
    let mut result = Vec::new();
    for face in faces {
        for index in 1..face.vertices.len() - 1 {
            let corners = [
                face.vertices[0],
                face.vertices[index],
                face.vertices[index + 1],
            ];
            let mut bounds = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
            for id in corners {
                for (axis, coordinate) in points[&id].iter().enumerate() {
                    bounds[0][axis] = bounds[0][axis].min(*coordinate);
                    bounds[1][axis] = bounds[1][axis].max(*coordinate);
                }
            }
            result.push(bounds);
        }
    }
    result
}

fn compare_cartesian_oracle(left: &Mesh, right: &Mesh) {
    let before = serde_json::to_vec(&(left, right)).unwrap();
    let ledger = general_boolean_ledger(left, right, GeneralBooleanLimits::default()).unwrap();
    let (a, b) = (raw_bounds(left), raw_bounds(right));
    let overlap = |x: [[f64; 3]; 2], y: [[f64; 3]; 2], axis: usize| {
        x[1][axis] >= y[0][axis] - ledger.tolerance && y[1][axis] >= x[0][axis] - ledger.tolerance
    };
    let mut expected = Vec::new();
    let mut x_overlaps = 0;
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            x_overlaps += usize::from(overlap(*x, *y, 0));
            if (0..3).all(|axis| overlap(*x, *y, axis)) {
                expected.push((i as u32, j as u32));
            }
        }
    }
    assert_eq!(
        ledger
            .candidates
            .iter()
            .map(|candidate| (candidate.left_triangle, candidate.right_triangle))
            .collect::<Vec<_>>(),
        expected
    );
    let sources_overlap = (0..3).all(|axis| {
        ledger.left.bounds.max[axis] >= ledger.right.bounds.min[axis] - ledger.tolerance
            && ledger.right.bounds.max[axis] >= ledger.left.bounds.min[axis] - ledger.tolerance
    });
    assert_eq!(
        ledger.aabb_tests,
        if sources_overlap { x_overlaps } else { 0 }
    );
    let mut reordered_left = left.clone();
    let mut reordered_right = right.clone();
    reordered_left.faces.reverse();
    reordered_left.vertices.reverse();
    reordered_right.faces.reverse();
    reordered_right.vertices.reverse();
    assert_eq!(
        ledger,
        general_boolean_ledger(
            &reordered_left,
            &reordered_right,
            GeneralBooleanLimits::default()
        )
        .unwrap()
    );
    assert_eq!(serde_json::to_vec(&(left, right)).unwrap(), before);
}

#[test]
fn sweep_matches_raw_cartesian_bounds_across_rotations_and_inclusive_ties() {
    let left = Mesh::cube("left", 2.0).unwrap();
    for index in 0..64 {
        let mut right = Mesh::cube("right", 2.0).unwrap();
        let angle = index as f32 * 0.03125;
        let (sine, cosine) = angle.sin_cos();
        for vertex in &mut right.vertices {
            let [x, y, z] = vertex.position;
            vertex.position = [
                x * cosine - y * sine + (index % 7) as f32 * 0.5,
                x * sine + y * cosine + 0.125,
                z + (index % 5) as f32 * 0.5,
            ];
        }
        compare_cartesian_oracle(&left, &right);
    }
    for x in [-4.0, -2.0, -0.0, 0.0, 2.0, 4.0] {
        compare_cartesian_oracle(&left, &boxes(&[[x, 0.0, 0.0]]));
    }
}

#[test]
fn separated_intervals_avoid_the_quadratic_cartesian_budget() {
    let centers = (0..128)
        .map(|index| [index as f32 * 10.0, 0.0, 0.0])
        .collect::<Vec<_>>();
    let shifted = centers
        .iter()
        .map(|p| [p[0] + 0.25, 0.125, 0.25])
        .collect::<Vec<_>>();
    let left = boxes(&centers);
    let right = boxes(&shifted);
    let result = general_boolean_ledger(&left, &right, GeneralBooleanLimits::default()).unwrap();
    assert_eq!(result.left.triangles.len(), 1536);
    assert!(result.left.triangles.len() * result.right.triangles.len() > 1_000_000);
    assert!(result.aabb_tests < 20_000);
    assert!(!result.candidates.is_empty());
    assert_eq!(result.pairs.len(), result.candidates.len());
}

#[test]
fn actual_test_and_candidate_caps_are_exact_and_fail_atomically() {
    let left = boxes(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
    let right = boxes(&[[0.5, 0.25, 0.25], [10.5, 0.25, 0.25]]);
    let result = general_boolean_ledger(&left, &right, GeneralBooleanLimits::default()).unwrap();
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let exact = GeneralBooleanLimits {
        max_aabb_tests: result.aabb_tests,
        max_candidate_pairs: result.candidates.len(),
        ..GeneralBooleanLimits::default()
    };
    assert_eq!(
        general_boolean_ledger(&left, &right, exact).unwrap(),
        result
    );
    for limits in [
        GeneralBooleanLimits {
            max_aabb_tests: result.aabb_tests - 1,
            ..exact
        },
        GeneralBooleanLimits {
            max_candidate_pairs: result.candidates.len() - 1,
            ..exact
        },
    ] {
        assert!(general_boolean_ledger(&left, &right, limits).is_err());
        assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    }
    // The overall AABBs overlap, but all source triangles are separated in Y.
    // Work remains capped even when every full primitive test is a miss.
    let misses = boxes(&[[0.0, -10.0, 0.0], [0.0, 10.0, 0.0]]);
    let middle = boxes(&[[0.0, 0.0, 0.0]]);
    let empty = general_boolean_ledger(&misses, &middle, GeneralBooleanLimits::default()).unwrap();
    assert!(empty.candidates.is_empty() && empty.aabb_tests > 0);
    let error = general_boolean_ledger(
        &misses,
        &middle,
        GeneralBooleanLimits {
            max_aabb_tests: 1,
            ..GeneralBooleanLimits::default()
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("AABB-test limit"));
}
