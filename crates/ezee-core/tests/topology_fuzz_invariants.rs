//! Bounded, reproducible mixed-edit exploration through public APIs.
//!
//! These are fixed-seed regressions, not sustained fuzzing or global intersection
//! proofs. Boolean is not exercised because the public kernel has no Boolean API.

use ezee_core::{Command, ComponentId as Id, EdgeRef, Mesh, ObjectId, Scene, TopologyChange};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // Fully specified integer arithmetic keeps failures reproducible without
        // an external RNG dependency or a platform-dependent random seed.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn index(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

fn allocator(mesh: &Mesh) -> u64 {
    serde_json::to_value(mesh).unwrap()["next_component_id"]
        .as_u64()
        .unwrap()
}

fn component_ids(mesh: &Mesh) -> (BTreeSet<Id>, BTreeSet<Id>) {
    (
        mesh.vertices.iter().map(|vertex| vertex.id).collect(),
        mesh.faces.iter().map(|face| face.id).collect(),
    )
}

fn source(seed: u64, size: f32) -> Mesh {
    let mut mesh = if seed % 2 == 0 {
        Mesh::cube("Seeded cube", size).unwrap()
    } else {
        Mesh::cylinder("Seeded cylinder", size * 0.5, size, 5, 1, true).unwrap()
    };
    mesh.project_uv0_box(1.0).unwrap();
    for face in &mut mesh.faces {
        face.material_slot = Some((seed % 3) as u32);
    }
    if seed % 3 != 0 {
        // Persisted IDs are not array indices; retain that distinction while
        // also perturbing both storage orders before any operation is selected.
        let mut value = serde_json::to_value(&mesh).unwrap();
        let map = |id: u64| id * 29 + 101;
        for vertex in value["vertices"].as_array_mut().unwrap() {
            vertex["id"] = map(vertex["id"].as_u64().unwrap()).into();
        }
        for face in value["faces"].as_array_mut().unwrap() {
            face["id"] = map(face["id"].as_u64().unwrap()).into();
            for id in face["vertices"].as_array_mut().unwrap() {
                *id = map(id.as_u64().unwrap()).into();
            }
        }
        let uv = value["uv0"].as_object_mut().unwrap();
        *uv = std::mem::take(uv)
            .into_iter()
            .map(|(id, corners)| (map(id.parse().unwrap()).to_string(), corners))
            .collect();
        value["next_component_id"] = map(allocator(&mesh)).into();
        value["vertices"].as_array_mut().unwrap().reverse();
        value["faces"].as_array_mut().unwrap().reverse();
        mesh = serde_json::from_value(value).unwrap();
    }
    mesh.weighted_normals().unwrap();
    mesh
}

/// Derive closed-surface topology directly from persisted polygon loops. Neither
/// the production edge inventory nor its validator supplies the oracle counts.
fn assert_closed_sphere(mesh: &Mesh) {
    let (vertices, faces) = component_ids(mesh);
    assert_eq!(vertices.len(), mesh.vertices.len());
    assert_eq!(faces.len(), mesh.faces.len());
    assert!(vertices.is_disjoint(&faces));
    assert!(vertices.iter().chain(&faces).all(|id| id.0 > 0));
    assert!(vertices
        .iter()
        .chain(&faces)
        .all(|id| id.0 < allocator(mesh)));
    let positions: BTreeMap<_, _> = mesh
        .vertices
        .iter()
        .map(|vertex| (vertex.id, DVec3::from_array(vertex.position.map(f64::from))))
        .collect();
    assert!(positions.values().all(|position| position.is_finite()));
    let mut edges = BTreeMap::<(Id, Id), Vec<(Id, Id, Id)>>::new();
    let mut incident = BTreeMap::<Id, BTreeSet<Id>>::new();
    let mut triangles = 0;
    let mut volume = 0.0;
    for face in &mesh.faces {
        assert!(face.vertices.len() >= 3);
        assert_eq!(
            face.vertices.iter().collect::<BTreeSet<_>>().len(),
            face.vertices.len()
        );
        let points: Vec<_> = face.vertices.iter().map(|id| positions[id]).collect();
        for i in 1..points.len() - 1 {
            assert!(
                (points[i] - points[0])
                    .cross(points[i + 1] - points[0])
                    .length_squared()
                    > 1.0e-18
            );
            volume += points[0].dot(points[i].cross(points[i + 1])) / 6.0;
            triangles += 1;
        }
        for (&from, &to) in face
            .vertices
            .iter()
            .zip(face.vertices.iter().cycle().skip(1))
            .take(face.vertices.len())
        {
            edges
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push((from, to, face.id));
            incident.entry(from).or_default().insert(face.id);
        }
        assert_eq!(mesh.uv0[&face.id].len(), face.vertices.len());
        assert!(mesh.uv0[&face.id]
            .iter()
            .flatten()
            .all(|value| value.is_finite()));
    }
    assert_eq!(incident.len(), vertices.len(), "orphaned vertex");
    assert_eq!(mesh.uv0.keys().copied().collect::<BTreeSet<_>>(), faces);
    let mut neighbors = BTreeMap::<Id, BTreeMap<Id, BTreeSet<Id>>>::new();
    for (&(a, b), uses) in &edges {
        assert_eq!(uses.len(), 2, "boundary or non-manifold edge");
        assert_eq!((uses[0].0, uses[0].1), (uses[1].1, uses[1].0));
        for vertex in [a, b] {
            let fan = neighbors.entry(vertex).or_default();
            fan.entry(uses[0].2).or_default().insert(uses[1].2);
            fan.entry(uses[1].2).or_default().insert(uses[0].2);
        }
    }
    for (vertex, face_ids) in &incident {
        let mut pending = vec![*face_ids.first().unwrap()];
        let mut seen = BTreeSet::new();
        while let Some(face) = pending.pop() {
            if seen.insert(face) {
                pending.extend(&neighbors[vertex][&face]);
            }
        }
        assert_eq!(&seen, face_ids, "disconnected vertex fan");
    }
    assert_eq!(
        vertices.len() as isize - edges.len() as isize + faces.len() as isize,
        2
    );
    assert!(volume > 0.0, "lost outward winding or solid volume");
    for (id, normals) in &mesh.corner_normals {
        assert!(faces.contains(id));
        assert_eq!(normals.len(), mesh.face(*id).unwrap().vertices.len());
        assert!(normals.iter().all(|normal| {
            let normal = DVec3::from_array(normal.map(f64::from));
            normal.is_finite() && normal.length_squared() > 1.0e-10
        }));
    }
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (stats.edges, stats.triangles, stats.boundary_edges),
        (edges.len(), triangles, 0)
    );
}

fn assert_change(before: &Mesh, after: &Mesh, change: &TopologyChange) {
    let (old_vertices, old_faces) = component_ids(before);
    let (new_vertices, new_faces) = component_ids(after);
    for (actual, expected) in [
        (
            &change.created_vertices,
            new_vertices.difference(&old_vertices).copied().collect(),
        ),
        (
            &change.removed_vertices,
            old_vertices.difference(&new_vertices).copied().collect(),
        ),
        (
            &change.created_faces,
            new_faces.difference(&old_faces).copied().collect(),
        ),
        (
            &change.removed_faces,
            old_faces.difference(&new_faces).copied().collect(),
        ),
    ] {
        assert_eq!(actual.iter().copied().collect::<BTreeSet<_>>(), expected);
        assert_eq!(actual.len(), expected.len(), "duplicate lineage IDs");
    }
    assert!(change
        .created_vertices
        .iter()
        .chain(&change.created_faces)
        .all(|id| id.0 >= allocator(before)));
    assert!(allocator(after) >= allocator(before));
    assert!(change
        .selected_faces
        .iter()
        .all(|id| new_faces.contains(id)));
    assert!(change
        .selected_vertices
        .iter()
        .all(|id| new_vertices.contains(id)));
    assert!(change
        .face_remap
        .values()
        .flatten()
        .all(|id| new_faces.contains(id)));
}

#[derive(Clone, Debug)]
enum Edit {
    Extrude(Id, f32),
    Inset(Id, f32),
    Loop(EdgeRef, f32),
    Bevel(EdgeRef, f32, u32),
    Triangulate(Id),
    Weld(EdgeRef, f32),
}

impl Edit {
    fn apply(&self, mesh: &mut Mesh) -> ezee_core::Result<TopologyChange> {
        match *self {
            Self::Extrude(face, distance) => mesh.extrude_faces(&[face], distance),
            Self::Inset(face, distance) => mesh.inset_faces(&[face], distance),
            Self::Loop(edge, position) => mesh.loop_cut(edge, position),
            Self::Bevel(edge, width, segments) => mesh.bevel_edges(&[edge], width, segments, 0.5),
            Self::Triangulate(face) => mesh.triangulate_faces(&[face]),
            Self::Weld(edge, distance) => mesh.merge_vertices(&[edge.from, edge.to], distance),
        }
    }

    fn reverse_edge(&self) -> Self {
        let reverse = |edge: EdgeRef| EdgeRef {
            from: edge.to,
            to: edge.from,
        };
        match *self {
            Self::Loop(edge, position) => Self::Loop(reverse(edge), position),
            Self::Bevel(edge, width, segments) => Self::Bevel(reverse(edge), width, segments),
            Self::Weld(edge, distance) => Self::Weld(reverse(edge), distance),
            _ => self.clone(),
        }
    }
}

#[test]
fn seeded_mixed_edits_have_replayable_geometry_lineage_and_atomic_rejections() {
    let mut successes = [0; 6];
    let mut rejections = [0; 6];
    for seed in 1..=24 {
        let size = [0.5, 2.0, 8.0][seed as usize % 3];
        let mut rng = Rng(seed * 0x9e37_79b9);
        let mut mesh = source(seed, size);
        let mut replay = mesh.clone();
        for step in 0..12 {
            let kind = (step + rng.index(6)) % 6;
            let face = mesh.faces[rng.index(mesh.faces.len())].id;
            let edges = mesh.edges().unwrap();
            let edge = edges[rng.index(edges.len())].edge;
            let fraction = [0.015, 0.04, 0.08][rng.index(3)];
            let invalid = rng.index(5) == 0;
            let length = DVec3::from_array(mesh.vertex(edge.from).unwrap().position.map(f64::from))
                .distance(DVec3::from_array(
                    mesh.vertex(edge.to).unwrap().position.map(f64::from),
                )) as f32;
            let edit = match kind {
                0 => Edit::Extrude(face, if invalid { 0.0 } else { size * fraction }),
                1 => Edit::Inset(
                    face,
                    if invalid {
                        size * 10.0
                    } else {
                        size * fraction
                    },
                ),
                2 => Edit::Loop(edge, if invalid { 1.0 } else { 0.2 + fraction * 5.0 }),
                3 => Edit::Bevel(edge, size * fraction * 0.5, if invalid { 0 } else { 2 }),
                4 => Edit::Triangulate(if invalid { Id(u64::MAX) } else { face }),
                _ => Edit::Weld(edge, if invalid { f32::NAN } else { length * 1.001 }),
            };
            let before = mesh.clone();
            let result = edit.apply(&mut mesh);
            let repeated = edit.reverse_edge().apply(&mut replay);
            match (result, repeated) {
                (Ok(change), Ok(repeated)) => {
                    successes[kind] += 1;
                    assert_change(&before, &mesh, &change);
                    assert_eq!(
                        serde_json::to_value(change).unwrap(),
                        serde_json::to_value(repeated).unwrap()
                    );
                    assert_closed_sphere(&mesh);
                }
                (Err(error), Err(repeated)) => {
                    rejections[kind] += 1;
                    assert_eq!(
                        error.info().code,
                        repeated.info().code,
                        "seed={seed} step={step} edit={edit:?}"
                    );
                    assert_eq!(mesh, before, "seed={seed} step={step} edit={edit:?}");
                }
                _ => panic!("non-deterministic result: seed={seed} step={step} edit={edit:?}"),
            }
            assert_eq!(mesh, replay, "seed={seed} step={step} edit={edit:?}");
            if step % 3 == 0 {
                // Continue the replay from persisted state, including attributes
                // and allocator, rather than retaining only an in-memory clone.
                replay = serde_json::from_slice(&serde_json::to_vec(&replay).unwrap()).unwrap();
            }
        }
    }
    eprintln!("mixed-edit successes by family: {successes:?}; rejections: {rejections:?}");
    assert!(successes.iter().all(|count| *count >= 4));
    assert!(rejections.iter().all(|count| *count >= 1));
}

#[test]
fn seeded_allocator_exhaustion_rolls_back_partially_built_candidates() {
    let mut rejected = 0;
    for seed in 1..=12 {
        let size = [0.5, 2.0, 8.0][seed as usize % 3];
        let mut mesh = source(seed * 2, size);
        let face = mesh.faces[seed as usize % mesh.faces.len()].id;
        let extruded = mesh.extrude_faces(&[face], size * 0.12).unwrap();
        let inset = mesh
            .inset_faces(&extruded.selected_faces, size * 0.08)
            .unwrap();
        mesh.weighted_normals().unwrap();
        let cap = inset.selected_faces[0];
        for remaining in [0, 1] {
            let mut value = serde_json::to_value(&mesh).unwrap();
            value["next_component_id"] = (u64::MAX - remaining).into();
            let exhausted: Mesh = serde_json::from_value(value).unwrap();
            let before = serde_json::to_vec(&exhausted).unwrap();
            for edit in [
                Edit::Extrude(cap, size * 0.02),
                Edit::Inset(cap, size * 0.02),
                Edit::Triangulate(cap),
            ] {
                let mut candidate = exhausted.clone();
                let error = edit.apply(&mut candidate).unwrap_err();
                assert!(
                    error.to_string().contains("space exhausted"),
                    "seed={seed} edit={edit:?}: {error}"
                );
                assert_eq!(serde_json::to_vec(&candidate).unwrap(), before);
                rejected += 1;
            }
        }
    }
    assert_eq!(rejected, 72);
}

fn scene_state(scene: &Scene) -> (Vec<u8>, Vec<u8>, String, bool, bool, Option<String>) {
    (
        serde_json::to_vec(scene).unwrap(),
        serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap(),
        scene.digest().unwrap(),
        scene.can_undo(),
        scene.can_redo(),
        scene.undo_label().map(str::to_owned),
    )
}

#[test]
fn seeded_failed_batches_preserve_redo_journal_and_future_allocations() {
    for seed in 1..=16 {
        let size = [0.5, 2.0, 8.0][seed as usize % 3];
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: format!("Rollback {seed}"),
                size,
            })
            .unwrap();
        scene
            .execute(Command::Extrude {
                object_id: ObjectId(1),
                face_ids: vec![Id(10)],
                distance: size * 0.1,
            })
            .unwrap();
        let cap = scene.selection().faces[0];
        scene
            .execute(Command::Inset {
                object_id: ObjectId(1),
                face_ids: vec![cap],
                amount: size * 0.06,
            })
            .unwrap();
        scene.undo().unwrap();
        assert!(scene.can_redo());
        let before = scene_state(&scene);
        let mut control = scene.clone();
        let prefix = vec![
            Command::Extrude {
                object_id: ObjectId(1),
                face_ids: vec![cap],
                distance: size * 0.03,
            },
            Command::CreateCube {
                name: "Must roll back".into(),
                size: size * 0.5,
            },
            Command::Rename {
                object_id: ObjectId(1),
                name: format!("Renamed {seed}"),
            },
        ];
        let failures = [
            Command::DeleteVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![Id(u64::MAX)],
            },
            Command::LoopCut {
                object_id: ObjectId(1),
                edge: EdgeRef::new(Id(1), Id(2)).unwrap(),
                position: 1.0,
            },
            Command::Delete {
                object_id: ObjectId(u64::MAX),
            },
        ];
        for failure in failures {
            let mut commands = prefix.clone();
            commands.push(failure);
            assert!(scene
                .execute_batch(scene.project_id, scene.revision, commands, false)
                .is_err());
            assert_eq!(scene_state(&scene), before, "seed={seed}");
        }
        // The rejected prefix allocated object and component IDs, changed
        // selection, and would clear redo if committed. A clean retry must have
        // exactly the state and journal of a control that never saw the failure.
        for target in [&mut scene, &mut control] {
            target
                .execute_batch(target.project_id, target.revision, prefix.clone(), false)
                .unwrap();
        }
        assert_eq!(scene_state(&scene), scene_state(&control));
        assert!(!scene.can_redo());
        scene.undo().unwrap();
        control.undo().unwrap();
        assert_eq!(scene_state(&scene), scene_state(&control));
        scene.redo().unwrap();
        control.redo().unwrap();
        assert_eq!(scene_state(&scene), scene_state(&control));
    }
}
