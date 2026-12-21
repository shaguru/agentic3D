//! Deterministic generated invariants for the editable topology kernel.
//!
//! Parameter/selection sweeps include sparse, reversed component storage. The
//! oracle derives incidence, winding, vertex fans, Euler characteristic, and
//! volume from polygon loops instead of trusting the production validator.

use ezee_core::{ComponentId as Id, EdgeRef, Mesh};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

fn mapped(id: u64, sparse: bool) -> Id {
    Id(if sparse { id * 17 + 31 } else { id })
}

fn edge(a: u64, b: u64, sparse: bool) -> EdgeRef {
    EdgeRef::new(mapped(a, sparse), mapped(b, sparse)).unwrap()
}

fn source_cube(size: f32, sparse: bool) -> Mesh {
    let mut mesh = Mesh::cube("Generated topology", size).unwrap();
    if sparse {
        // Reindex through the public persisted format: IDs are never indexes.
        let mut value = serde_json::to_value(&mesh).unwrap();
        for vertex in value["vertices"].as_array_mut().unwrap() {
            vertex["id"] = mapped(vertex["id"].as_u64().unwrap(), true).0.into();
        }
        for face in value["faces"].as_array_mut().unwrap() {
            face["id"] = mapped(face["id"].as_u64().unwrap(), true).0.into();
            for vertex in face["vertices"].as_array_mut().unwrap() {
                *vertex = mapped(vertex.as_u64().unwrap(), true).0.into();
            }
        }
        value["vertices"].as_array_mut().unwrap().reverse();
        value["faces"].as_array_mut().unwrap().reverse();
        value["next_component_id"] = (mapped(14, true).0 + 1).into();
        mesh = serde_json::from_value(value).unwrap();
    }
    mesh.project_uv0_box(1.0).unwrap();
    mesh.weighted_normals().unwrap();
    mesh
}

fn assert_invariants(mesh: &Mesh, expected_boundary: usize, expected_euler: isize) {
    let positions: BTreeMap<_, _> = mesh
        .vertices
        .iter()
        .map(|vertex| (vertex.id, DVec3::from_array(vertex.position.map(f64::from))))
        .collect();
    assert_eq!(positions.len(), mesh.vertices.len(), "duplicate vertex IDs");
    assert!(positions.values().all(|point| point.is_finite()));
    let face_ids: BTreeSet<_> = mesh.faces.iter().map(|face| face.id).collect();
    assert_eq!(face_ids.len(), mesh.faces.len(), "duplicate face IDs");
    assert!(face_ids.iter().all(|id| !positions.contains_key(id)));
    let max_id = positions
        .keys()
        .chain(face_ids.iter())
        .map(|id| id.0)
        .max()
        .unwrap();
    assert!(positions.keys().chain(face_ids.iter()).all(|id| id.0 > 0));
    assert!(
        serde_json::to_value(mesh).unwrap()["next_component_id"]
            .as_u64()
            .unwrap()
            > max_id
    );

    let mut incidence = BTreeMap::<EdgeRef, Vec<(Id, Id, Id)>>::new();
    let mut incident_faces = BTreeMap::<Id, BTreeSet<Id>>::new();
    let mut triangle_count = 0;
    let mut signed_volume = 0.0;
    for face in &mesh.faces {
        assert!(face.vertices.len() >= 3);
        let unique: BTreeSet<_> = face.vertices.iter().copied().collect();
        assert_eq!(unique.len(), face.vertices.len(), "face repeats a vertex");
        triangle_count += face.vertices.len() - 2;
        let points: Vec<_> = face.vertices.iter().map(|id| positions[id]).collect();
        for i in 1..points.len() - 1 {
            let cross = (points[i] - points[0]).cross(points[i + 1] - points[0]);
            assert!(cross.length_squared() > 1e-16, "degenerate face triangle");
            signed_volume += points[0].dot(points[i].cross(points[i + 1])) / 6.0;
        }
        for vertex in &face.vertices {
            incident_faces.entry(*vertex).or_default().insert(face.id);
        }
        for (from, to) in face
            .vertices
            .iter()
            .zip(face.vertices.iter().cycle().skip(1))
            .take(face.vertices.len())
        {
            incidence
                .entry(EdgeRef::new(*from, *to).unwrap())
                .or_default()
                .push((*from, *to, face.id));
        }
    }
    assert_eq!(
        incident_faces.len(),
        positions.len(),
        "orphaned vertex remains"
    );
    let mut boundary_degrees = BTreeMap::<Id, usize>::new();
    let mut face_neighbors = BTreeMap::<Id, BTreeMap<Id, BTreeSet<Id>>>::new();
    for (edge, uses) in &incidence {
        assert!((1..=2).contains(&uses.len()), "non-manifold edge {edge:?}");
        if uses.len() == 1 {
            *boundary_degrees.entry(edge.from).or_default() += 1;
            *boundary_degrees.entry(edge.to).or_default() += 1;
        } else {
            assert_eq!(
                (uses[0].0, uses[0].1),
                (uses[1].1, uses[1].0),
                "inconsistent winding"
            );
            for vertex in [edge.from, edge.to] {
                let neighbors = face_neighbors.entry(vertex).or_default();
                neighbors.entry(uses[0].2).or_default().insert(uses[1].2);
                neighbors.entry(uses[1].2).or_default().insert(uses[0].2);
            }
        }
    }
    assert!(
        boundary_degrees.values().all(|degree| *degree == 2),
        "boundary must form loops"
    );
    // A bow-tie can pass edge-incidence checks. Every vertex's faces must
    // instead form one connected fan through its incident shared edges.
    for (vertex, faces) in &incident_faces {
        let mut pending = vec![*faces.first().unwrap()];
        let mut visited = BTreeSet::new();
        while let Some(face) = pending.pop() {
            if visited.insert(face) {
                if let Some(neighbors) = face_neighbors.get(vertex).and_then(|map| map.get(&face)) {
                    pending.extend(neighbors);
                }
            }
        }
        assert_eq!(&visited, faces, "disconnected fan at vertex {vertex:?}");
    }
    let boundary = incidence.values().filter(|uses| uses.len() == 1).count();
    assert_eq!(boundary, expected_boundary);
    assert_eq!(
        positions.len() as isize - incidence.len() as isize + face_ids.len() as isize,
        expected_euler
    );
    if boundary == 0 {
        assert!(
            signed_volume > 0.0,
            "closed model must retain outward winding and positive volume"
        );
    }
    let uv_ids: BTreeSet<_> = mesh.uv0.keys().copied().collect();
    assert_eq!(uv_ids, face_ids, "UV entries must match faces exactly");
    for face in &mesh.faces {
        assert_eq!(mesh.uv0[&face.id].len(), face.vertices.len());
        assert!(mesh.uv0[&face.id]
            .iter()
            .flatten()
            .all(|value| value.is_finite()));
    }
    assert!(
        mesh.corner_normals.is_empty(),
        "topology edits must invalidate derived normals"
    );
    let stats = mesh.validate().unwrap();
    assert_eq!(boundary, stats.boundary_edges);
    assert_eq!(incidence.len(), stats.edges);
    assert_eq!(triangle_count, stats.triangles);
}

fn assert_atomic_failure(
    source: &Mesh,
    operation: impl FnOnce(&mut Mesh) -> ezee_core::Result<ezee_core::TopologyChange>,
) {
    let mut mesh = source.clone();
    assert!(operation(&mut mesh).is_err());
    assert_eq!(&mesh, source, "failed edit changed data or allocator");
    assert_invariants(&mesh, 0, 2);
}

#[test]
fn generated_face_extrude_and_inset_preserve_manifold_ids_uvs_and_winding() {
    for size in [0.5_f32, 2.0, 10.0] {
        for sparse in [false, true] {
            let source = source_cube(size, sparse);
            for face in &source.faces {
                for fraction in [0.025_f32, 0.08, 0.15] {
                    for sign in [-1.0, 1.0] {
                        let mut mesh = source.clone();
                        mesh.extrude_faces(&[face.id], size * fraction * sign)
                            .unwrap();
                        assert_invariants(&mesh, 0, 2);
                    }
                    let mut mesh = source.clone();
                    mesh.inset_faces(&[face.id], size * fraction).unwrap();
                    assert_invariants(&mesh, 0, 2);
                }
            }
        }
    }
}

#[test]
fn generated_edge_bevels_and_loop_cuts_preserve_manifold_ids_uvs_and_winding() {
    for size in [0.5_f32, 2.0, 10.0] {
        for sparse in [false, true] {
            let source = source_cube(size, sparse);
            for entry in source.edges().unwrap() {
                for segments in [1, 2, 4] {
                    let mut mesh = source.clone();
                    mesh.bevel_edges(&[entry.edge], size * 0.08, segments, 0.5)
                        .unwrap();
                    assert_invariants(&mesh, 0, 2);
                }
                for position in [0.2, 0.5, 0.8] {
                    let mut mesh = source.clone();
                    mesh.loop_cut(entry.edge, position).unwrap();
                    assert_invariants(&mesh, 0, 2);
                }
            }
        }
    }
}

#[test]
fn generated_welds_and_all_component_deletions_preserve_expected_topology() {
    for size in [0.5_f32, 2.0, 10.0] {
        for sparse in [false, true] {
            let source = source_cube(size, sparse);
            for face in &source.faces {
                let mut mesh = source.clone();
                mesh.delete_faces(&[face.id]).unwrap();
                assert_invariants(&mesh, 4, 1);
            }
            for vertex in &source.vertices {
                let mut mesh = source.clone();
                mesh.delete_vertices(&[vertex.id]).unwrap();
                assert_invariants(&mesh, 6, 1);
            }
            for entry in source.edges().unwrap() {
                let mut deleted = source.clone();
                deleted.delete_edges(&[entry.edge]).unwrap();
                assert_invariants(&deleted, 6, 1);
                let mut welded = source.clone();
                welded
                    .merge_vertices(&[entry.edge.from, entry.edge.to], size * 1.01)
                    .unwrap();
                assert_invariants(&welded, 0, 2);
                let mut reversed = source.clone();
                reversed
                    .merge_vertices(&[entry.edge.to, entry.edge.from], size * 1.01)
                    .unwrap();
                assert_eq!(reversed, welded, "weld selection order must be irrelevant");
            }
        }
    }
}

#[test]
fn generated_mixed_modeling_sequences_preserve_invariants_after_each_step() {
    for size in [0.5_f32, 2.0, 10.0] {
        for sparse in [false, true] {
            for fraction in [0.08_f32, 0.15] {
                let mut mesh = source_cube(size, sparse);
                let inset = mesh
                    .inset_faces(&[mapped(10, sparse)], size * fraction)
                    .unwrap();
                assert_invariants(&mesh, 0, 2);
                mesh.extrude_faces(&inset.selected_faces, size * 0.25)
                    .unwrap();
                assert_invariants(&mesh, 0, 2);
                mesh.loop_cut(edge(1, 5, sparse), 0.6).unwrap();
                assert_invariants(&mesh, 0, 2);
                mesh = mesh.bevel_all_edges(size * 0.01, 1, 0.5).unwrap();
                assert_invariants(&mesh, 0, 2);
                let cap = mesh
                    .faces
                    .iter()
                    .find(|face| face.vertices.len() == 4)
                    .unwrap();
                let corners = cap.vertices.len();
                mesh.delete_faces(&[cap.id]).unwrap();
                assert_invariants(&mesh, corners, 1);
            }
        }
    }
}

#[test]
fn generated_failed_edits_preserve_mesh_and_allocator_after_prior_success() {
    for size in [0.5_f32, 2.0, 10.0] {
        for sparse in [false, true] {
            let mut source = source_cube(size, sparse);
            source.loop_cut(edge(1, 2, sparse), 0.35).unwrap();
            let missing = Id(1_000_000);
            let face = source.faces[0].id;
            let seed = source.edges().unwrap()[0].edge;
            let endpoints = vec![seed.from, seed.to];
            assert_atomic_failure(&source, |mesh| mesh.extrude_faces(&[face], 0.0));
            assert_atomic_failure(&source, |mesh| mesh.inset_faces(&[face], size * 2.0));
            assert_atomic_failure(&source, |mesh| {
                mesh.bevel_edges(&[seed], size * 0.1, 0, 0.5)
            });
            assert_atomic_failure(&source, |mesh| mesh.loop_cut(seed, 1.0));
            assert_atomic_failure(&source, |mesh| mesh.merge_vertices(&endpoints, f32::NAN));
            assert_atomic_failure(&source, |mesh| mesh.delete_faces(&[face, missing]));
            assert_atomic_failure(&source, |mesh| mesh.delete_edges(&[seed, seed]));
            assert_atomic_failure(&source, |mesh| mesh.delete_vertices(&[seed.from, missing]));
        }
    }
}

#[test]
fn editable_ring_keeps_two_boundaries_but_each_face_has_one_loop() {
    let mut ring = Mesh::plane("Square frame", 6.0, 6.0, 3, 3).unwrap();
    let center = ring.faces[4].clone();
    ring.delete_faces(&[center.id]).unwrap();
    let bytes = serde_json::to_vec(&ring).unwrap();
    let reopened: Mesh = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reopened, ring);
    let stats = reopened.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (16, 24, 8, 16)
    );

    let half = reopened.half_edges().unwrap();
    let mut boundary = BTreeMap::new();
    let mut visited = BTreeSet::new();
    for face in &reopened.faces {
        let start = half
            .iter()
            .position(|h| h.face == face.id && h.from == face.vertices[0])
            .unwrap();
        let mut cursor = start;
        for (i, &vertex) in face.vertices.iter().enumerate() {
            let h = &half[cursor];
            assert!(visited.insert(cursor));
            assert_eq!(
                (h.face, h.from, h.to),
                (
                    face.id,
                    vertex,
                    face.vertices[(i + 1) % face.vertices.len()]
                )
            );
            assert_eq!(half[h.next].previous, cursor);
            assert_eq!(half[h.previous].next, cursor);
            if let Some(twin) = h.twin {
                let t = &half[twin];
                assert_eq!((t.from, t.to, t.twin), (h.to, h.from, Some(cursor)));
                assert_ne!(t.face, h.face);
            } else {
                assert!(boundary.insert(h.from, h.to).is_none());
            }
            cursor = h.next;
        }
        assert_eq!(cursor, start);
    }
    assert_eq!(visited.len(), 32);
    assert_eq!(visited.len(), half.len());
    let mut loops = Vec::new();
    while let Some((&start, _)) = boundary.first_key_value() {
        let mut vertex = start;
        let mut vertices = Vec::new();
        loop {
            vertices.push(vertex);
            vertex = boundary
                .remove(&vertex)
                .expect("directed boundary remains closed");
            if vertex == start {
                break;
            }
        }
        loops.push(vertices);
    }
    loops.sort_by_key(Vec::len);
    assert_eq!(loops.iter().map(Vec::len).collect::<Vec<_>>(), [4, 12]);
    let mut inner = center.vertices.clone();
    inner[1..].reverse(); // The surrounding sheet takes the opposite winding.
    assert_eq!(loops[0], inner);
    let triangles = reopened.triangles_renderable().unwrap();
    assert_eq!(triangles.len(), 16);
    assert!(triangles.iter().all(|t| reopened.face(t.face).is_ok()));
    let area: f64 = triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.positions.map(|p| DVec3::from_array(p.map(f64::from)));
            (b - a).cross(c - a).z / 2.0
        })
        .sum();
    assert!(
        (area - 32.0).abs() < 1.0e-5,
        "the 2x2 opening must remain empty"
    );

    // A consumer must not silently ignore a second contour and fill the opening.
    let mut raw = serde_json::to_value(&ring).unwrap();
    raw["faces"][0]["holes"] = serde_json::json!([inner]);
    assert!(serde_json::from_value::<Mesh>(raw)
        .unwrap_err()
        .to_string()
        .contains("unknown field `holes`"));
}
