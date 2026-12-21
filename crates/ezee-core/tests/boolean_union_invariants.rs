//! Boolean disjoint-union contract and operand oracles.
//!
//! The production API exposes a mesh-level disjoint-union groundwork operation,
//! but no scene command or intersecting CSG kernel yet. These tests exercise
//! the exact preflight boundary and independent invariants that the operation
//! and its future command/API surfaces must satisfy. They are not sustained
//! fuzzing evidence.

use ezee_core::{boolean_mesh_summary, boolean_preflight, BooleanOperandRelation, Mesh};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Debug, PartialEq)]
struct UnionOracle {
    vertices: usize,
    edges: usize,
    faces: usize,
    triangles: usize,
    boundary_edges: usize,
    signed_volume: f64,
    volume: f64,
}

type FaceLineage = (u64, Option<u32>, Vec<[f32; 2]>, Vec<[f32; 3]>);

fn cube(name: &str) -> Mesh {
    Mesh::cube(name, 2.0).unwrap()
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

fn serialized(mesh: &Mesh) -> Vec<u8> {
    serde_json::to_vec(mesh).unwrap()
}

fn closed_manifold_oracle(mesh: &Mesh) -> UnionOracle {
    let stats = mesh.validate_renderable().unwrap();
    let edges = mesh.half_edges().unwrap();
    for (index, edge) in edges.iter().enumerate() {
        let twin = edge.twin.expect("closed solid edge needs a twin");
        assert_eq!(edges[twin].twin, Some(index));
    }
    let summary = boolean_mesh_summary(mesh).unwrap();
    assert_eq!(stats.boundary_edges, 0);
    assert!(summary.signed_volume > 0.0);
    assert!(summary.volume > 0.0);
    UnionOracle {
        vertices: stats.vertices,
        edges: stats.edges,
        faces: stats.faces,
        triangles: stats.triangles,
        boundary_edges: stats.boundary_edges,
        signed_volume: summary.signed_volume,
        volume: summary.volume,
    }
}

fn disjoint_union_oracle(left: &Mesh, right: &Mesh) -> UnionOracle {
    let left = closed_manifold_oracle(left);
    let right = closed_manifold_oracle(right);
    UnionOracle {
        vertices: left.vertices + right.vertices,
        edges: left.edges + right.edges,
        faces: left.faces + right.faces,
        triangles: left.triangles + right.triangles,
        boundary_edges: 0,
        signed_volume: left.signed_volume + right.signed_volume,
        volume: left.volume + right.volume,
    }
}

fn face_lineage(mesh: &Mesh) -> Vec<FaceLineage> {
    mesh.faces
        .iter()
        .map(|face| {
            (
                face.id.0,
                face.material_slot,
                mesh.uv0.get(&face.id).cloned().unwrap_or_default(),
                mesh.corner_normals
                    .get(&face.id)
                    .cloned()
                    .unwrap_or_default(),
            )
        })
        .collect()
}

fn remap_sparse(mut value: Value, base: u64) -> Mesh {
    let mut vertex_ids = BTreeMap::new();
    for (index, vertex) in value["vertices"].as_array().unwrap().iter().enumerate() {
        vertex_ids.insert(vertex["id"].as_u64().unwrap(), base + index as u64 * 137);
    }
    let mut face_ids = BTreeMap::new();
    for (index, face) in value["faces"].as_array().unwrap().iter().enumerate() {
        face_ids.insert(
            face["id"].as_u64().unwrap(),
            base + 100_000 + index as u64 * 137,
        );
    }
    for vertex in value["vertices"].as_array_mut().unwrap() {
        let old = vertex["id"].as_u64().unwrap();
        vertex["id"] = json!(vertex_ids[&old]);
    }
    for face in value["faces"].as_array_mut().unwrap() {
        let old_face = face["id"].as_u64().unwrap();
        face["id"] = json!(face_ids[&old_face]);
        for id in face["vertices"].as_array_mut().unwrap() {
            let old_vertex = id.as_u64().unwrap();
            *id = json!(vertex_ids[&old_vertex]);
        }
    }
    for key in ["uv0", "corner_normals"] {
        if let Some(map) = value.get_mut(key).and_then(Value::as_object_mut) {
            let entries = std::mem::take(map);
            for (old, payload) in entries {
                let old_id = old.parse::<u64>().unwrap();
                map.insert(face_ids[&old_id].to_string(), payload);
            }
        }
    }
    value["vertices"].as_array_mut().unwrap().reverse();
    value["faces"].as_array_mut().unwrap().reverse();
    value["next_component_id"] = json!(base + 200_000);
    serde_json::from_value(value).unwrap()
}

fn assert_no_panic<T>(label: &str, operation: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(operation))
        .unwrap_or_else(|payload| panic!("Boolean preflight panicked for {label}: {payload:?}"))
}

#[test]
fn disjoint_operands_have_deterministic_closed_union_oracle() {
    let left = cube("left");
    let right = translated(cube("right"), [3.0, 0.0, 0.0]);
    let expected = disjoint_union_oracle(&left, &right);
    let first = boolean_preflight(&left, &right).unwrap();
    let second = boolean_preflight(&left, &right).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.relation, BooleanOperandRelation::Disjoint);
    assert_eq!(first.left.boundary_edges, 0);
    assert_eq!(first.right.boundary_edges, 0);
    assert!(first.left.signed_volume > 0.0 && first.right.signed_volume > 0.0);
    assert_eq!(
        UnionOracle {
            vertices: first.left.vertices + first.right.vertices,
            edges: first.left.edges + first.right.edges,
            faces: first.left.faces + first.right.faces,
            triangles: first.left.triangles + first.right.triangles,
            boundary_edges: 0,
            signed_volume: first.left.signed_volume + first.right.signed_volume,
            volume: first.left.volume + first.right.volume,
        },
        expected
    );
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
}

#[test]
fn uv_corner_normal_and_material_lineage_are_preserved_on_preflight_inputs() {
    let mut left = cube("lineage-left");
    let mut right = remap_sparse(
        serde_json::to_value(translated(cube("lineage-right"), [3.0, 0.0, 0.0])).unwrap(),
        20_000_000_000,
    );
    left.project_uv0_box(1.0).unwrap();
    right.project_uv0_box(1.0).unwrap();
    left.weighted_normals().unwrap();
    right.weighted_normals().unwrap();
    for (index, face) in left.faces.iter_mut().enumerate() {
        face.material_slot = Some(index as u32 + 10);
    }
    for (index, face) in right.faces.iter_mut().enumerate() {
        face.material_slot = Some(index as u32 + 20);
    }
    let left_before = serialized(&left);
    let right_before = serialized(&right);
    let left_lineage = face_lineage(&left);
    let right_lineage = face_lineage(&right);

    boolean_preflight(&left, &right).unwrap();

    assert_eq!(serialized(&left), left_before);
    assert_eq!(serialized(&right), right_before);
    assert_eq!(face_lineage(&left), left_lineage);
    assert_eq!(face_lineage(&right), right_lineage);
    let expected_face_ids: BTreeSet<_> = left_lineage
        .iter()
        .chain(right_lineage.iter())
        .map(|entry| entry.0)
        .collect();
    assert_eq!(
        expected_face_ids.len(),
        left.faces.len() + right.faces.len()
    );
}

#[test]
fn sparse_ids_and_reversed_storage_keep_disjoint_classification() {
    let left = remap_sparse(
        serde_json::to_value(cube("sparse-left")).unwrap(),
        10_000_000_000,
    );
    let right = remap_sparse(
        serde_json::to_value(translated(cube("sparse-right"), [3.0, 0.0, 0.0])).unwrap(),
        20_000_000_000,
    );
    let first = assert_no_panic("sparse disjoint operands", || {
        boolean_preflight(&left, &right)
    })
    .unwrap();
    let second = boolean_preflight(&left, &right).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.relation, BooleanOperandRelation::Disjoint);
    assert_eq!(first.left.vertices, 8);
    assert_eq!(first.right.faces, 6);
    assert_eq!(first.left.boundary_edges + first.right.boundary_edges, 0);
}

#[test]
fn touching_overlap_and_invalid_operands_reject_atomically() {
    let cases = [
        ("touching-face", [2.0, 0.0, 0.0]),
        ("touching-edge", [2.0, 2.0, 0.0]),
        ("touching-point", [2.0, 2.0, 2.0]),
        ("overlap", [1.0, 0.0, 0.0]),
        ("nested", [0.0, 0.0, 0.0]),
    ];
    for (label, offset) in cases {
        let left = cube(label);
        let right = translated(cube("other"), offset);
        let left_before = serialized(&left);
        let right_before = serialized(&right);
        let error = assert_no_panic(label, || boolean_preflight(&left, &right)).unwrap_err();
        assert!(error.to_string().contains("boolean preflight rejects"));
        assert_eq!(serialized(&left), left_before);
        assert_eq!(serialized(&right), right_before);
    }

    let mut open = Mesh::plane("open", 2.0, 2.0, 1, 1).unwrap();
    let closed = cube("closed");
    let open_before = serialized(&open);
    assert!(boolean_preflight(&open, &closed).is_err());
    assert_eq!(serialized(&open), open_before);

    open = cube("nonfinite");
    open.vertices[0].position[0] = f32::NAN;
    let invalid_before = serialized(&open);
    assert!(boolean_preflight(&open, &closed).is_err());
    assert_eq!(serialized(&open), invalid_before);
}

#[test]
#[ignore = "scene/command Boolean union parity is not exposed yet; future contract"]
fn boolean_union_output_contract_waits_for_kernel() {
    // Once a scene-level `boolean_union` operation exists, feed it the
    // disjoint operands and compare its output to `disjoint_union_oracle`:
    // counts and closed-manifold incidence, positive volume per connected
    // component, deterministic serialized output, sparse IDs,
    // UV/corner-normal/material lineage, and atomic rejection of
    // touching/overlapping/invalid inputs.
    let _ = disjoint_union_oracle(&cube("left"), &translated(cube("right"), [3.0, 0.0, 0.0]));
}
