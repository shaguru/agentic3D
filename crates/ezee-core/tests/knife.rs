use ezee_core::{
    Command, CommandResult, ComponentId as Id, EdgeRef, KnifeCut, KnifePoint, Mesh, ObjectId, Scene,
};
use glam::Vec3;
use serde_json::json;
use std::collections::BTreeMap;

fn vertex(id: u64) -> KnifePoint {
    KnifePoint::Vertex { vertex_id: Id(id) }
}
fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}
fn point(a: u64, b: u64, position: f32) -> KnifePoint {
    KnifePoint::Edge {
        edge: edge(a, b),
        position,
    }
}
fn cut(face: u64, start: KnifePoint, end: KnifePoint) -> KnifeCut {
    KnifeCut {
        face_id: Id(face),
        start,
        end,
    }
}
fn rectangle() -> Mesh {
    Mesh::plane("Knife", 2., 2., 1, 1).unwrap()
}
fn halves() -> Vec<KnifeCut> {
    vec![cut(5, point(1, 3, 0.5), point(2, 4, 0.5))]
}
fn source() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Knife".into(),
            width: 2.,
            length: 2.,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    scene
}
fn command() -> Command {
    Command::Knife {
        object_id: ObjectId(1),
        cuts: halves(),
    }
}
fn volume(mesh: &Mesh) -> f64 {
    mesh.triangles()
        .unwrap()
        .iter()
        .map(|triangle| {
            let p = triangle.positions.map(|p| Vec3::from(p).as_dvec3());
            p[0].dot(p[1].cross(p[2])) / 6.0
        })
        .sum()
}

#[test]
fn fractional_cut_creates_shared_vertices_convex_children_and_stable_lineage() {
    let mut mesh = rectangle();
    mesh.weighted_normals().unwrap();
    let source = mesh.clone();
    let change = mesh.knife(&halves()).unwrap();
    assert_eq!(&mesh.vertices[..source.vertices.len()], &source.vertices);
    assert_eq!(change.created_vertices, vec![Id(6), Id(7)]);
    assert_eq!(change.removed_faces, vec![Id(5)]);
    assert_eq!(change.created_faces, vec![Id(8), Id(9)]);
    assert_eq!(change.face_remap[&Id(5)], change.created_faces);
    assert_eq!(change.selected_faces, change.created_faces);
    assert_eq!(change.selected_edges, vec![edge(6, 7)]);
    assert_eq!(change.removed_edges, vec![edge(1, 3), edge(2, 4)]);
    assert_eq!(change.split_edges.len(), 2);
    assert_eq!(mesh.vertex(Id(6)).unwrap().position, [-1., 0., 0.]);
    assert_eq!(mesh.vertex(Id(7)).unwrap().position, [1., 0., 0.]);
    assert!(change.removed_vertices.is_empty() && change.edge_chains.is_empty());
    assert_eq!(mesh.validate_renderable().unwrap().boundary_edges, 6);
    for face in &mesh.faces {
        assert_eq!(face.vertices.len(), 4);
        assert!(mesh.normal(face).unwrap().z > 0.99);
        for (index, id) in face.vertices.iter().enumerate() {
            let p = mesh.vertex(*id).unwrap().position;
            assert_eq!(
                mesh.uv0[&face.id][index],
                [(p[0] + 1.) / 2., (p[1] + 1.) / 2.]
            );
            assert_eq!(mesh.corner_normals[&face.id][index], [0., 0., 1.]);
        }
    }
}

#[test]
fn vertex_diagonal_and_vertex_to_edge_cuts_preserve_winding_without_inventing_unneeded_vertices() {
    for reverse in [false, true] {
        let mut mesh = rectangle();
        if reverse {
            mesh.flip_normals(&[Id(5)]).unwrap();
        }
        let source = mesh.clone();
        let change = mesh.knife(&[cut(5, vertex(1), vertex(4))]).unwrap();
        assert_eq!(mesh.vertices, source.vertices);
        assert!(change.created_vertices.is_empty());
        assert_eq!(change.selected_edges, vec![edge(1, 4)]);
        assert_eq!(mesh.faces.len(), 2);
        assert!(mesh.faces.iter().all(|face| face.vertices.len() == 3));
        assert!(mesh
            .faces
            .iter()
            .all(|face| mesh.normal(face).unwrap().z * if reverse { -1. } else { 1. } > 0.99));
        let mut mixed = source;
        let change = mixed.knife(&[cut(5, vertex(1), point(2, 4, 0.3))]).unwrap();
        assert_eq!(change.created_vertices.len(), 1);
        assert_eq!(mixed.faces.len(), 2);
        mixed.validate_renderable().unwrap();
    }
}

#[test]
fn neighboring_closed_cube_faces_split_without_t_junctions_or_volume_changes() {
    let mut mesh = Mesh::cube("Closed", 2.).unwrap();
    mesh.project_uv0_box(1.).unwrap();
    mesh.weighted_normals().unwrap();
    let source = mesh.clone();
    let before = volume(&mesh);
    let change = mesh
        .knife(&[cut(9, point(1, 4, 0.5), point(2, 3, 0.5))])
        .unwrap();
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
    assert!((volume(&mesh) - before).abs() < 1e-9);
    assert_eq!(&mesh.vertices[..source.vertices.len()], &source.vertices);
    assert_eq!(change.removed_faces, vec![Id(9), Id(13), Id(14)]);
    assert_eq!(change.face_remap[&Id(9)].len(), 2);
    assert_eq!(change.face_remap[&Id(13)].len(), 3);
    assert_eq!(change.face_remap[&Id(14)].len(), 3);
    for parent in [Id(10), Id(11), Id(12)] {
        assert_eq!(mesh.face(parent).unwrap(), source.face(parent).unwrap());
        assert_eq!(mesh.uv0[&parent], source.uv0[&parent]);
        assert_eq!(mesh.corner_normals[&parent], source.corner_normals[&parent]);
    }
    for (parent, children) in &change.face_remap {
        let normal = source.normal(source.face(*parent).unwrap()).unwrap();
        for id in children {
            assert!(mesh.normal(mesh.face(*id).unwrap()).unwrap().dot(normal) > 0.99);
        }
    }
    for split in &change.split_edges {
        let incidents: Vec<_> = mesh
            .faces
            .iter()
            .filter(|face| face.vertices.contains(&split.vertex))
            .collect();
        assert!(incidents.len() >= 3);
        assert!(!mesh
            .edges()
            .unwrap()
            .iter()
            .any(|entry| entry.edge == split.original));
        assert!(split.replacements.iter().all(|edge| mesh
            .edges()
            .unwrap()
            .iter()
            .any(|entry| entry.edge == *edge && entry.faces.len() == 2)));
    }
}

#[test]
fn cross_face_path_reuses_shared_points_and_preserves_each_parent_seams_materials_and_normals() {
    let mut mesh = Mesh::plane("Path", 6., 2., 3, 1).unwrap();
    for (index, face) in mesh.faces.iter_mut().enumerate() {
        face.material_slot = Some(index as u32);
        let normal = Vec3::new(0., index as f32 * 0.2, 1.).normalize().to_array();
        mesh.corner_normals.insert(face.id, vec![normal; 4]);
        if index == 2 {
            mesh.uv0.remove(&face.id);
        } else {
            for uv in mesh.uv0.get_mut(&face.id).unwrap() {
                uv[0] += index as f32 * 10.;
            }
        }
    }
    let source = mesh.clone();
    let cuts = vec![
        cut(9, point(1, 5, 0.25), point(2, 6, 0.25)),
        cut(10, point(2, 6, 0.25), point(3, 7, 0.6)),
    ];
    let change = mesh.knife(&cuts).unwrap();
    assert_eq!(change.created_vertices.len(), 3);
    assert_eq!(change.selected_edges.len(), 2);
    assert_eq!(change.face_remap[&Id(11)].len(), 3);
    assert_eq!(change.selected_faces.len(), 4);
    assert_eq!(mesh.validate_renderable().unwrap().boundary_edges, 9);
    let fractions: BTreeMap<EdgeRef, f32> =
        [(edge(1, 5), 0.25), (edge(2, 6), 0.25), (edge(3, 7), 0.6)]
            .into_iter()
            .collect();
    let new_points: BTreeMap<_, _> = change
        .split_edges
        .iter()
        .map(|split| (split.vertex, (split.original, fractions[&split.original])))
        .collect();
    for (parent, children) in &change.face_remap {
        let old = source.face(*parent).unwrap();
        for child in children {
            let face = mesh.face(*child).unwrap();
            assert_eq!(face.material_slot, old.material_slot);
            assert_eq!(
                mesh.uv0.contains_key(child),
                source.uv0.contains_key(parent)
            );
            for (index, id) in face.vertices.iter().enumerate() {
                if let Some(old_index) = old.vertices.iter().position(|value| value == id) {
                    if let Some(uv) = source.uv0.get(parent) {
                        assert_eq!(mesh.uv0[child][index], uv[old_index]);
                    }
                    assert_eq!(
                        mesh.corner_normals[child][index],
                        source.corner_normals[parent][old_index]
                    );
                } else {
                    let (edge, t) = new_points[id];
                    let a = old.vertices.iter().position(|id| *id == edge.from).unwrap();
                    let b = old.vertices.iter().position(|id| *id == edge.to).unwrap();
                    if let Some(uv) = source.uv0.get(parent) {
                        let expected: [f32; 2] = std::array::from_fn(|axis| {
                            (f64::from(uv[a][axis]) * (1. - f64::from(t))
                                + f64::from(uv[b][axis]) * f64::from(t))
                                as f32
                        });
                        assert_eq!(mesh.uv0[child][index], expected);
                    }
                    let expected = (Vec3::from(source.corner_normals[parent][a]).as_dvec3()
                        * (1. - f64::from(t))
                        + Vec3::from(source.corner_normals[parent][b]).as_dvec3() * f64::from(t))
                    .normalize()
                    .as_vec3();
                    assert!(
                        Vec3::from(mesh.corner_normals[child][index]).distance(expected) < 1e-6
                    );
                }
            }
        }
    }
}

#[test]
fn same_face_multiple_chords_and_shared_endpoint_fans_have_stable_order_and_edge_chains() {
    let source = rectangle();
    let cuts = vec![
        cut(5, point(1, 3, 0.25), point(2, 4, 0.25)),
        cut(5, point(1, 3, 0.75), point(2, 4, 0.75)),
    ];
    let mut mesh = source.clone();
    let change = mesh.knife(&cuts).unwrap();
    assert_eq!(mesh.faces.len(), 3);
    assert!(mesh.faces.iter().all(|face| face.vertices.len() == 4));
    assert_eq!(change.edge_chains.len(), 2);
    assert!(change.split_edges.is_empty());
    assert!(change
        .edge_chains
        .iter()
        .all(|chain| chain.vertices.len() == 2 && chain.replacements.len() == 3));
    let mut reversed = cuts;
    reversed.reverse();
    for cut in &mut reversed {
        std::mem::swap(&mut cut.start, &mut cut.end);
        for endpoint in [&mut cut.start, &mut cut.end] {
            if let KnifePoint::Edge { edge, .. } = endpoint {
                std::mem::swap(&mut edge.from, &mut edge.to);
            }
        }
    }
    let mut actual = source.clone();
    let actual_change = actual.knife(&reversed).unwrap();
    assert_eq!(actual, mesh);
    assert_eq!(
        serde_json::to_value(actual_change).unwrap(),
        serde_json::to_value(change).unwrap()
    );
    let mut fan = source;
    let change = fan
        .knife(&[
            cut(5, vertex(1), vertex(4)),
            cut(5, vertex(1), point(2, 4, 0.5)),
        ])
        .unwrap();
    assert_eq!(fan.faces.len(), 3);
    assert_eq!(change.selected_edges.len(), 2);
    assert!(fan.faces.iter().all(|face| face.vertices.len() == 3));
}

#[test]
fn invalid_duplicate_boundary_and_foreign_endpoints_reject_atomically() {
    let source = rectangle();
    let valid = halves().remove(0);
    let cases = vec![
        vec![],
        vec![cut(999, vertex(1), vertex(4))],
        vec![cut(5, vertex(999), vertex(4))],
        vec![cut(5, point(1, 4, 0.5), vertex(3))],
        vec![cut(5, vertex(1), vertex(1))],
        vec![cut(5, vertex(1), vertex(2))],
        vec![cut(5, point(1, 2, 0.2), point(1, 2, 0.8))],
        vec![valid.clone(), valid.clone()],
    ];
    for cuts in cases {
        let mut mesh = source.clone();
        assert!(mesh.knife(&cuts).is_err(), "unexpected success: {cuts:?}");
        assert_eq!(mesh, source);
    }
    for value in [0., 1., -0.5, 1.5, f32::NAN, f32::INFINITY] {
        let mut mesh = source.clone();
        assert!(mesh
            .knife(&[cut(5, point(1, 3, value), point(2, 4, 0.5))])
            .is_err());
        assert_eq!(mesh, source);
    }
}

#[test]
fn tiny_valid_fractions_are_not_clamped_and_unrepresentable_points_or_normals_reject() {
    let mut mesh = rectangle();
    for vertex in &mut mesh.vertices {
        vertex.position[1] += 1.;
    }
    mesh.knife(&[cut(5, point(1, 3, 1e-6), point(2, 4, 1e-6))])
        .unwrap();
    assert!(mesh
        .vertices
        .iter()
        .any(|vertex| vertex.position[1] > 0. && vertex.position[1] < 1e-5));
    let mut collapsed = rectangle();
    let before = collapsed.clone();
    assert!(collapsed
        .knife(&[cut(5, point(1, 3, f32::from_bits(1)), point(2, 4, 0.5))])
        .is_err());
    assert_eq!(collapsed, before);
    let mut normals = rectangle();
    normals.corner_normals.insert(
        Id(5),
        vec![[1., 0., 0.], [1., 0., 0.], [-1., 0., 0.], [-1., 0., 0.]],
    );
    normals.validate_renderable().unwrap();
    let before = normals.clone();
    assert!(normals
        .knife(&halves())
        .unwrap_err()
        .to_string()
        .contains("normal cancels"));
    assert_eq!(normals, before);
}

#[test]
fn allocator_exhaustion_late_in_vertex_or_face_allocation_never_consumes_source_ids() {
    for remaining in [0, 1, 2, 3] {
        let mut value = serde_json::to_value(rectangle()).unwrap();
        value["next_component_id"] = json!(u64::MAX - remaining);
        let mut mesh: Mesh = serde_json::from_value(value).unwrap();
        let before = mesh.clone();
        assert!(mesh.knife(&halves()).is_err());
        assert_eq!(mesh, before);
    }
}

#[test]
fn command_dry_run_failed_batch_history_save_reopen_and_replay_are_atomic() {
    let mut scene = source();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let predicted = scene
        .execute_batch(scene.project_id, scene.revision, vec![command()], true)
        .unwrap();
    assert!(
        matches!(&predicted.results[0],CommandResult::TopologyChanged {change,..} if change.created_faces.len()==2)
    );
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                command(),
                Command::DeleteFaces {
                    object_id: ObjectId(1),
                    face_ids: vec![Id(999)]
                }
            ],
            false
        )
        .is_err());
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    scene.execute(command()).unwrap();
    let expected = scene.digest().unwrap();
    assert_eq!(scene.selection().edges.len(), 1);
    assert!(scene.selection().faces.is_empty() && scene.selection().vertices.is_empty());
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before["digest"].as_str().unwrap());
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), expected);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("knife.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(path).unwrap().digest().unwrap(), expected);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        expected
    );
    let value = json!({"command":"mesh.knife","args":{"object_id":1,"cuts":[{"face_id":5,"start":{"kind":"vertex","vertex_id":1},"end":{"kind":"edge","edge":{"from":2,"to":4},"position":0.5}}]}});
    let command: Command = serde_json::from_value(value).unwrap();
    assert_eq!(command.name(), "mesh.knife");
    assert!(serde_json::from_value::<Command>(
        json!({"command":"mesh.knife","args":{"object_id":1}})
    )
    .is_err());
}

#[test]
fn shape_key_guard_and_invalid_source_leave_the_scene_and_history_untouched() {
    let mut scene = source();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Stable topology".into(),
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    assert!(scene
        .execute(command())
        .unwrap_err()
        .to_string()
        .contains("shape keys"));
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    let mut mesh = rectangle();
    mesh.vertices[3].position[2] = 1.;
    let before = mesh.clone();
    assert!(mesh.knife(&halves()).is_err());
    assert_eq!(mesh, before);
}
