use ezee_core::{Command, CommandResult, ComponentId, EdgeRef, EzeeError, Mesh, ObjectId, Scene};
use glam::Vec3;
use serde_json::json;
use std::collections::BTreeSet;

fn edge(from: u64, to: u64) -> EdgeRef {
    EdgeRef::new(ComponentId(from), ComponentId(to)).unwrap()
}

/// Three quads with deliberately scrambled vertex IDs, so canonical endpoint
/// order cannot accidentally substitute for propagated cut orientation.
fn strip() -> Mesh {
    let bottom = [1, 6, 3, 8];
    let top = [5, 2, 7, 4];
    let mut vertices = Vec::new();
    for i in 0..4 {
        vertices.push(json!({"id":bottom[i],"position":[i as f32,0.,0.]}));
        vertices.push(json!({"id":top[i],"position":[i as f32,1.,0.]}));
    }
    let faces: Vec<_> = (0..3)
        .map(|i| {
            json!({
                "id":i + 9,"vertices":[bottom[i],bottom[i+1],top[i+1],top[i]]
            })
        })
        .collect();
    let mesh: Mesh = serde_json::from_value(json!({
        "name":"open strip", "vertices":vertices,"faces":faces,"next_component_id":12
    }))
    .unwrap();
    mesh.validate().unwrap();
    mesh
}

fn scene_with_cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.,
        })
        .unwrap();
    scene
}

#[test]
fn closed_ring_has_no_cracks_and_reports_complete_mappings() {
    let mut mesh = Mesh::cube("cube", 2.).unwrap();
    let before = mesh.clone();
    let old_edges: BTreeSet<_> = before
        .edges()
        .unwrap()
        .into_iter()
        .map(|e| e.edge)
        .collect();
    let change = mesh.loop_cut(edge(1, 2), 0.25).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (12, 20, 10, 0)
    );
    assert_eq!(change.created_vertices.len(), 4);
    assert_eq!(change.created_faces.len(), 8);
    assert_eq!(change.removed_faces.len(), 4);
    assert_eq!(change.selected_edges.len(), 4);
    assert!(change.selected_faces.is_empty());
    for vertex in &before.vertices {
        assert_eq!(mesh.vertex(vertex.id).unwrap(), vertex);
    }
    let inventory = mesh.edges().unwrap();
    let new_edges: BTreeSet<_> = inventory.iter().map(|e| e.edge).collect();
    let removed_edges: BTreeSet<_> = change.split_edges.iter().map(|e| e.original).collect();
    assert_eq!(
        old_edges
            .difference(&new_edges)
            .copied()
            .collect::<BTreeSet<_>>(),
        removed_edges
    );
    for split in &change.split_edges {
        assert!(split.replacements.iter().all(|e| new_edges.contains(e)));
        let p = Vec3::from(mesh.vertex(split.vertex).unwrap().position);
        assert!((p.x + 0.5).abs() < 1e-6); // continuous plane, not alternating offsets
        let a = Vec3::from(before.vertex(split.original.from).unwrap().position);
        let b = Vec3::from(before.vertex(split.original.to).unwrap().position);
        assert!(p.distance(a) > 0.);
        assert!(p.distance(b) > 0.);
        assert!((p.distance(a) + p.distance(b) - a.distance(b)).abs() < 1e-5);
    }
    let mut mapped = Vec::new();
    for (retired, children) in &change.face_remap {
        assert!(mesh.face(*retired).is_err());
        assert_eq!(children.len(), 2);
        for child in children {
            assert!(
                mesh.normal(mesh.face(*child).unwrap())
                    .unwrap()
                    .dot(before.normal(before.face(*retired).unwrap()).unwrap())
                    > 0.999
            );
        }
        mapped.extend(children.iter().copied());
    }
    assert_eq!(mapped, change.created_faces);
    for original in before
        .faces
        .iter()
        .filter(|f| !change.removed_faces.contains(&f.id))
    {
        assert_eq!(mesh.face(original.id).unwrap(), original);
    }
    for selected in &change.selected_edges {
        assert_eq!(
            inventory
                .iter()
                .find(|e| e.edge == *selected)
                .unwrap()
                .faces
                .len(),
            2
        );
    }
}

#[test]
fn open_strip_is_traversed_both_ways_from_an_interior_seed() {
    let mut mesh = strip();
    let change = mesh.loop_cut(edge(2, 6), 0.25).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (12, 17, 6, 10)
    );
    assert_eq!(change.split_edges.len(), 4);
    assert_eq!(change.selected_edges.len(), 3);
    for id in change.created_vertices {
        assert!((mesh.vertex(id).unwrap().position[1] - 0.75).abs() < 1e-6);
    }
    assert!(mesh.faces.iter().all(|f| f.vertices.len() == 4));
    assert_eq!(mesh.triangles().unwrap().len(), 12);
}

#[test]
fn boundary_seed_single_quad_and_reversed_endpoints_are_supported() {
    let mut forward = strip();
    let mut reverse = forward.clone();
    let a = forward.loop_cut(edge(1, 5), 0.2).unwrap();
    let b = reverse
        .loop_cut(
            EdgeRef {
                from: ComponentId(5),
                to: ComponentId(1),
            },
            0.2,
        )
        .unwrap();
    assert_eq!(forward, reverse);
    assert_eq!(
        serde_json::to_value(a).unwrap(),
        serde_json::to_value(b).unwrap()
    );
    let mut quad = strip();
    quad.faces.truncate(1);
    quad.vertices.retain(|v| [1, 6, 2, 5].contains(&v.id.0));
    let cut = quad.loop_cut(edge(1, 5), 0.5).unwrap();
    assert_eq!(cut.created_vertices.len(), 2);
    assert_eq!(quad.validate().unwrap().boundary_edges, 6);
}

#[test]
fn invalid_positions_edges_and_non_quad_paths_leave_allocator_unchanged() {
    let mut mesh = strip();
    let before = mesh.clone();
    for position in [f32::NAN, f32::INFINITY, -1., 0., 1., 2., 1e-7] {
        assert!(mesh.loop_cut(edge(1, 5), position).is_err());
        assert_eq!(mesh, before);
    }
    for missing in [edge(1, 2), edge(1, 999)] {
        assert!(matches!(
            mesh.loop_cut(missing, 0.5),
            Err(EzeeError::EdgeNotFound { .. })
        ));
        assert_eq!(mesh, before);
    }
    assert!(mesh
        .loop_cut(
            EdgeRef {
                from: ComponentId(1),
                to: ComponentId(1)
            },
            0.5
        )
        .is_err());
    // A valid triangle at the far end must reject a partially traversed strip.
    mesh.faces[2].vertices.remove(1);
    mesh.validate().unwrap();
    let mixed = mesh.clone();
    let error = mesh.loop_cut(edge(1, 5), 0.5).unwrap_err();
    assert!(error.to_string().contains("not a quad"));
    assert_eq!(mesh, mixed);
    let mut data = serde_json::to_value(before).unwrap();
    data["next_component_id"] = json!(u64::MAX);
    let mut exhausted: Mesh = serde_json::from_value(data).unwrap();
    let original = exhausted.clone();
    assert!(exhausted.loop_cut(edge(1, 5), 0.5).is_err());
    assert_eq!(exhausted, original);

    // A valid source can still produce an invalid, numerically thin child.
    let mut tiny = Mesh::cube("tiny", 0.001).unwrap();
    let original = tiny.clone();
    assert!(tiny.loop_cut(edge(1, 2), 0.00001).is_err());
    assert_eq!(tiny, original);
}

#[test]
fn offset_sweep_and_successive_perpendicular_cuts_preserve_manifold() {
    for size in [0.05, 1., 100.] {
        for position in [0.01, 0.2, 0.5, 0.8, 0.99] {
            let mut mesh = Mesh::cube("sweep", size).unwrap();
            mesh.loop_cut(edge(1, 2), position).unwrap();
            mesh.loop_cut(edge(1, 4), 0.4).unwrap();
            let stats = mesh.validate().unwrap();
            assert_eq!(stats.boundary_edges, 0);
            assert_eq!(
                stats.vertices as isize - stats.edges as isize + stats.faces as isize,
                2
            );
        }
    }
}

#[test]
fn multiple_cuts_report_complete_final_chains_and_even_spacing() {
    let mut mesh = Mesh::cube("multi", 2.).unwrap();
    let before = mesh.clone();
    let change = mesh.loop_cut_multiple(edge(1, 2), 3, 0.2).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (
            stats.vertices,
            stats.edges,
            stats.faces,
            stats.boundary_edges
        ),
        (20, 36, 18, 0)
    );
    assert_eq!(change.created_vertices.len(), 12);
    assert_eq!(change.created_faces.len(), 16);
    assert_eq!(change.removed_faces.len(), 4);
    assert_eq!(change.edge_chains.len(), 4);
    assert!(change.split_edges.is_empty());
    assert_eq!(change.selected_edges.len(), 12);
    assert!(change.selected_faces.is_empty());
    let inventory: BTreeSet<_> = mesh
        .edges()
        .unwrap()
        .into_iter()
        .map(|entry| entry.edge)
        .collect();
    let original_edges: BTreeSet<_> = before
        .edges()
        .unwrap()
        .into_iter()
        .map(|entry| entry.edge)
        .collect();
    let retired_edges: BTreeSet<_> = change
        .edge_chains
        .iter()
        .map(|chain| chain.original)
        .collect();
    assert_eq!(
        original_edges
            .difference(&inventory)
            .copied()
            .collect::<BTreeSet<_>>(),
        retired_edges
    );
    for chain in &change.edge_chains {
        assert_eq!(chain.vertices.len(), 3);
        assert_eq!(chain.replacements.len(), 4);
        let a = Vec3::from(before.vertex(chain.original.from).unwrap().position);
        let b = Vec3::from(before.vertex(chain.original.to).unwrap().position);
        let mut points = vec![chain.original.from];
        points.extend(chain.vertices.iter().copied());
        points.push(chain.original.to);
        for (pair, replacement) in points.windows(2).zip(&chain.replacements) {
            assert_eq!(*replacement, edge(pair[0].0, pair[1].0));
            assert!(inventory.contains(replacement));
        }
        let mut previous_fraction = 0.0;
        let mut x_positions = Vec::new();
        for vertex_id in &chain.vertices {
            let point = Vec3::from(mesh.vertex(*vertex_id).unwrap().position);
            let fraction = (point - a).dot(b - a) / a.distance_squared(b);
            assert!(fraction > previous_fraction && fraction < 1.0);
            assert!(point.distance(a.lerp(b, fraction)) < 1.0e-6);
            previous_fraction = fraction;
            x_positions.push(point.x);
        }
        x_positions.sort_by(f32::total_cmp);
        for (actual, expected) in x_positions.iter().zip([-0.4, 0.1, 0.6]) {
            assert!((*actual - expected).abs() < 1.0e-6);
        }
    }
    assert!(change
        .created_vertices
        .iter()
        .all(|id| mesh.vertex(*id).is_ok()));
    assert!(change.created_faces.iter().all(|id| mesh.face(*id).is_ok()));
    for (retired, children) in &change.face_remap {
        assert_eq!(children.len(), 4);
        assert!(mesh.face(*retired).is_err());
        for child in children {
            assert!(
                mesh.normal(mesh.face(*child).unwrap())
                    .unwrap()
                    .dot(before.normal(before.face(*retired).unwrap()).unwrap())
                    > 0.999
            );
        }
    }
    for vertex in &before.vertices {
        assert_eq!(mesh.vertex(vertex.id).unwrap(), vertex);
    }
    for face in &before.faces {
        if !change.removed_faces.contains(&face.id) {
            assert_eq!(mesh.face(face.id).unwrap(), face);
        }
    }
}

#[test]
fn multiple_cuts_support_open_strips_scrambled_ids_and_reversed_seeds() {
    let mut forward = strip();
    let mut reverse = forward.clone();
    let first = forward.loop_cut_multiple(edge(2, 6), 4, 0.33).unwrap();
    let second = reverse
        .loop_cut_multiple(
            EdgeRef {
                from: ComponentId(6),
                to: ComponentId(2),
            },
            4,
            0.33,
        )
        .unwrap();
    assert_eq!(forward, reverse);
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(&second).unwrap()
    );
    let stats = forward.validate().unwrap();
    assert_eq!(
        (stats.vertices, stats.faces, stats.boundary_edges),
        (24, 15, 16)
    );
    assert_eq!(first.selected_edges.len(), 12);
    for index in 0..4 {
        let expected_y = 1.0 - (index as f32 + 1.33) / 5.0;
        assert_eq!(
            first
                .created_vertices
                .iter()
                .filter(|id| {
                    (forward.vertex(**id).unwrap().position[1] - expected_y).abs() < 1.0e-6
                })
                .count(),
            4
        );
    }
    assert!(forward.faces.iter().all(|face| face.vertices.len() == 4));
}

#[test]
fn count_one_matches_existing_single_cut_exactly_and_large_counts_stay_closed() {
    for slide in [-0.99, -0.3, 0.0, 0.3, 0.99] {
        let mut multiple = Mesh::cube("same", 2.).unwrap();
        let mut single = multiple.clone();
        let actual = multiple.loop_cut_multiple(edge(1, 2), 1, slide).unwrap();
        let expected = single.loop_cut(edge(1, 2), (1.0 + slide) / 2.0).unwrap();
        assert_eq!(multiple, single);
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
    for count in [2, 8, 32, 64] {
        let mut mesh = Mesh::cube("dense", 2.).unwrap();
        let changes = mesh.loop_cut_multiple(edge(1, 2), count, 0.0).unwrap();
        let stats = mesh.validate().unwrap();
        assert_eq!(stats.boundary_edges, 0);
        assert_eq!(
            stats.vertices as isize - stats.edges as isize + stats.faces as isize,
            2
        );
        assert_eq!(changes.selected_edges.len(), 4 * count as usize);
    }
}

#[test]
fn absolute_offset_uses_each_crossed_edge_length_and_rejects_boundary_crossing_atomically() {
    let mut mesh = strip();
    // Keep the strip planar while giving the crossed vertical edges different
    // lengths. The offset must remain a physical distance, not one normalized
    // fraction copied from the seed edge.
    for (id, y) in [(2, 1.5), (4, 2.5), (7, 1.25)] {
        mesh.vertices
            .iter_mut()
            .find(|vertex| vertex.id == ComponentId(id))
            .unwrap()
            .position[1] = y;
    }
    mesh.validate().unwrap();
    let before = mesh.clone();
    let change = mesh.loop_cut_offset(edge(2, 6), 1, 0.2).unwrap();
    assert_eq!(change.split_edges.len(), 4);
    let mut shifts = Vec::new();
    for split in &change.split_edges {
        let a = Vec3::from(before.vertex(split.original.from).unwrap().position);
        let b = Vec3::from(before.vertex(split.original.to).unwrap().position);
        let point = Vec3::from(mesh.vertex(split.vertex).unwrap().position);
        let fraction = (point - a).dot(b - a) / a.distance_squared(b);
        shifts.push((fraction - 0.5).abs());
        let expected = 0.2 / a.distance(b);
        assert!((shifts.last().unwrap() - expected).abs() < 1.0e-5);
    }
    shifts.sort_by(f32::total_cmp);
    assert!(shifts
        .windows(2)
        .any(|pair| (pair[0] - pair[1]).abs() > 1.0e-3));
    assert_eq!(mesh.validate().unwrap().boundary_edges, 10);

    let mut invalid = before.clone();
    let snapshot = invalid.clone();
    assert!(invalid.loop_cut_offset(edge(2, 6), 1, 1.0).is_err());
    assert_eq!(invalid, snapshot);

    let mut zero = before.clone();
    let mut legacy = before;
    let actual = zero.loop_cut_offset(edge(2, 6), 3, 0.0).unwrap();
    let expected = legacy.loop_cut_multiple(edge(2, 6), 3, 0.0).unwrap();
    assert_eq!(zero, legacy);
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn absolute_offset_sign_orientation_counts_and_zero_parity_are_stable() {
    for count in [1, 3, 64] {
        let mut zero = Mesh::cube("same", 2.0).unwrap();
        let mut legacy = zero.clone();
        let actual = zero.loop_cut_offset(edge(1, 2), count, 0.0).unwrap();
        let expected = legacy.loop_cut_multiple(edge(1, 2), count, 0.0).unwrap();
        assert_eq!(zero, legacy);
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
    for offset in [-0.25, 0.25] {
        let mut forward = Mesh::cube("signed", 2.0).unwrap();
        let mut reverse = forward.clone();
        let change = forward.loop_cut_offset(edge(1, 2), 3, offset).unwrap();
        let same = reverse
            .loop_cut_offset(
                EdgeRef {
                    from: ComponentId(2),
                    to: ComponentId(1),
                },
                3,
                offset,
            )
            .unwrap();
        assert_eq!(forward, reverse);
        assert_eq!(
            serde_json::to_value(&change).unwrap(),
            serde_json::to_value(same).unwrap()
        );
        for chain in &change.edge_chains {
            let mut points: Vec<_> = chain
                .vertices
                .iter()
                .map(|id| forward.vertex(*id).unwrap().position[0])
                .collect();
            points.sort_by(f32::total_cmp);
            for (actual, centered) in points.iter().zip([-0.5, 0.0, 0.5]) {
                assert!((*actual - (centered + offset)).abs() < 1.0e-6);
            }
        }
        assert_eq!(forward.validate().unwrap().boundary_edges, 0);
    }
}

#[test]
fn absolute_offset_preserves_source_attributes_and_rolls_back_invalid_or_exhausted_meshes() {
    let mut mesh = Mesh::cube("attributes", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    for (index, face) in mesh.faces.iter_mut().enumerate() {
        face.material_slot = Some(index as u32);
    }
    mesh.weighted_normals().unwrap();
    let original = mesh.clone();
    let change = mesh.loop_cut_offset(edge(1, 2), 2, 0.2).unwrap();
    assert!(mesh.corner_normals.is_empty());
    for (id, children) in change.face_remap {
        let source = original.face(id).unwrap();
        assert_eq!(children.len(), 3);
        for child in children {
            let face = mesh.face(child).unwrap();
            assert_eq!(face.material_slot, source.material_slot);
            for i in 0..4 {
                let next = (i + 1) % 4;
                let uv_length = glam::Vec2::from(mesh.uv0[&child][i])
                    .distance(glam::Vec2::from(mesh.uv0[&child][next]));
                let edge_length = Vec3::from(mesh.vertex(face.vertices[i]).unwrap().position)
                    .distance(Vec3::from(
                        mesh.vertex(face.vertices[next]).unwrap().position,
                    ));
                assert!((uv_length - edge_length).abs() < 1.0e-5);
            }
        }
    }
    for (count, offset) in [
        (0, 0.0),
        (65, 0.0),
        (1, f32::NAN),
        (1, f32::INFINITY),
        (3, 0.5),
        (3, -0.5),
        (64, 0.04),
        (64, -0.04),
    ] {
        let mut invalid = original.clone();
        assert!(invalid.loop_cut_offset(edge(1, 2), count, offset).is_err());
        assert_eq!(invalid, original);
    }
    let mut data = serde_json::to_value(&original).unwrap();
    data["next_component_id"] = json!(u64::MAX - 3);
    let mut exhausted: Mesh = serde_json::from_value(data).unwrap();
    let before = exhausted.clone();
    assert!(exhausted.loop_cut_offset(edge(1, 2), 3, 0.1).is_err());
    assert_eq!(exhausted, before);
}

#[test]
fn absolute_offset_command_covers_dry_run_history_replay_schema_and_shape_guards() {
    let object_id = ObjectId(1);
    let mut scene = scene_with_cube();
    let command = Command::LoopCutOffset {
        object_id,
        edge: edge(1, 2),
        count: 3,
        offset: -0.2,
    };
    let input = serde_json::to_value(&command).unwrap();
    assert_eq!(input["command"], "mesh.loop_cut_offset");
    assert!((input["args"]["offset"].as_f64().unwrap() + 0.2).abs() < 1.0e-6);
    let before = scene.summary().unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    let actual = scene.execute(command.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(dry.results).unwrap(),
        serde_json::to_value(&actual.results).unwrap()
    );
    let CommandResult::TopologyChanged { change, .. } = &actual.results[0] else {
        panic!()
    };
    assert_eq!(scene.selection().edges, change.selected_edges);
    let digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before["digest"]);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("absolute-offset.ezee");
    scene.save(&project).unwrap();
    assert_eq!(Scene::open(&project).unwrap().digest().unwrap(), digest);
    let log = scene.command_log_file().unwrap();
    let base = folder.path().join("base.ezee");
    std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
    let mut replay = Scene::open(&base).unwrap();
    replay.replay_command_log(&log, false).unwrap();
    assert_eq!(replay.digest().unwrap(), digest);
    let previous = scene.summary().unwrap();
    assert!(matches!(
        scene.execute_batch(
            scene.project_id,
            scene.revision - 1,
            vec![command.clone()],
            false
        ),
        Err(EzeeError::RevisionConflict { .. })
    ));
    assert_eq!(scene.summary().unwrap(), previous);

    let mut guarded = scene_with_cube();
    guarded
        .execute(Command::AddShapeKey {
            object_id,
            name: "Preserve shape basis".into(),
        })
        .unwrap();
    let previous = guarded.summary().unwrap();
    assert!(guarded.execute(command).is_err());
    assert_eq!(guarded.summary().unwrap(), previous);
}

#[test]
fn multiple_cut_invalid_inputs_numerical_collapse_and_exhaustion_are_atomic() {
    let mut mesh = Mesh::cube("multi", 2.).unwrap();
    let before = mesh.clone();
    for (count, slide) in [
        (0, 0.0),
        (65, 0.0),
        (2, f32::NAN),
        (2, f32::INFINITY),
        (2, 1.0),
        (2, -1.0),
    ] {
        assert!(mesh.loop_cut_multiple(edge(1, 2), count, slide).is_err());
        assert_eq!(mesh, before);
    }
    assert!(mesh.loop_cut_multiple(edge(1, 999), 4, 0.0).is_err());
    assert_eq!(mesh, before);
    let mut mixed = strip();
    mixed.faces[2].vertices.remove(1);
    let original = mixed.clone();
    assert!(mixed
        .loop_cut_multiple(edge(1, 5), 3, 0.0)
        .unwrap_err()
        .to_string()
        .contains("not a quad"));
    assert_eq!(mixed, original);
    let mut data = serde_json::to_value(before).unwrap();
    data["next_component_id"] = json!(u64::MAX - 5);
    let mut exhausted: Mesh = serde_json::from_value(data).unwrap();
    let original = exhausted.clone();
    assert!(exhausted.loop_cut_multiple(edge(1, 2), 4, 0.0).is_err());
    assert_eq!(exhausted, original);
    let mut tiny = Mesh::cube("tiny", 0.001).unwrap();
    let original = tiny.clone();
    assert!(tiny.loop_cut_multiple(edge(1, 2), 64, 0.99).is_err());
    assert_eq!(tiny, original);
}

#[test]
fn multiple_cut_preserves_materials_uv_seams_and_clears_stale_corner_normals() {
    let mut mesh = Mesh::cube("attributes", 2.).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    for (index, face) in mesh.faces.iter_mut().enumerate() {
        face.material_slot = Some(index as u32);
    }
    mesh.weighted_normals().unwrap();
    let before = mesh.clone();
    let change = mesh.loop_cut_multiple(edge(1, 2), 3, -0.2).unwrap();
    assert!(mesh.corner_normals.is_empty());
    for (source, children) in &change.face_remap {
        let original = before.face(*source).unwrap();
        for child_id in children {
            let child = mesh.face(*child_id).unwrap();
            assert_eq!(child.material_slot, original.material_slot);
            assert_eq!(mesh.uv0[child_id].len(), 4);
            let uv = &mesh.uv0[child_id];
            for i in 0..4 {
                assert!(
                    (glam::Vec2::from(uv[i]).distance(glam::Vec2::from(uv[(i + 1) % 4]))
                        - Vec3::from(mesh.vertex(child.vertices[i]).unwrap().position).distance(
                            Vec3::from(mesh.vertex(child.vertices[(i + 1) % 4]).unwrap().position)
                        ))
                    .abs()
                        < 1.0e-5
                );
            }
        }
    }
    assert!(change
        .removed_faces
        .iter()
        .all(|face| !mesh.uv0.contains_key(face)));
}

#[test]
fn multiple_command_dry_run_preview_history_replay_and_save_reopen() {
    let mut scene = scene_with_cube();
    let original = scene.digest().unwrap();
    let command = Command::LoopCutMultiple {
        object_id: ObjectId(1),
        edge: edge(1, 2),
        count: 3,
        slide: 0.2,
    };
    let preview = scene.preview_commands(vec![command.clone()]).unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(scene.digest().unwrap(), original);
    let actual = scene.execute(command.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&dry.results).unwrap(),
        serde_json::to_value(&actual.results).unwrap()
    );
    assert_eq!(scene.digest().unwrap(), preview.digest().unwrap());
    let CommandResult::TopologyChanged { change, .. } = &actual.results[0] else {
        panic!()
    };
    assert_eq!(scene.selection().edges, change.selected_edges);
    let edited = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), original);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), edited);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        edited
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("multiple.ezee");
    scene.save(&file).unwrap();
    assert_eq!(Scene::open(file).unwrap().digest().unwrap(), edited);
    scene.undo().unwrap();
    let branched = scene.execute(command).unwrap();
    let CommandResult::TopologyChanged { change: branch, .. } = &branched.results[0] else {
        panic!()
    };
    assert!(branch.created_vertices[0] > *change.created_vertices.last().unwrap());
    assert!(!scene.can_redo());
}

#[test]
fn multiple_cut_retires_named_edge_sets_and_respects_shape_key_guards() {
    let object_id = ObjectId(1);
    let command = Command::LoopCutMultiple {
        object_id,
        edge: edge(1, 2),
        count: 3,
        slide: 0.0,
    };
    let mut scene = scene_with_cube();
    scene
        .execute(Command::SelectEdges {
            object_id,
            edges: vec![edge(1, 2)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "source-seed".into(),
        })
        .unwrap();
    assert_eq!(scene.selection_sets().len(), 1);
    scene.execute(command.clone()).unwrap();
    assert!(scene.selection_sets().is_empty());
    scene.undo().unwrap();
    assert_eq!(scene.selection_sets().len(), 1);
    scene.redo().unwrap();
    assert!(scene.selection_sets().is_empty());

    let mut guarded = scene_with_cube();
    guarded
        .execute(Command::AddShapeKey {
            object_id,
            name: "Preserve basis".into(),
        })
        .unwrap();
    let before = guarded.summary().unwrap();
    assert!(guarded.execute(command.clone()).is_err());
    assert_eq!(guarded.summary().unwrap(), before);
    assert!(guarded
        .execute_batch(
            guarded.project_id,
            guarded.revision,
            vec![
                Command::Rename {
                    object_id,
                    name: "Must roll back".into(),
                },
                command,
            ],
            false,
        )
        .is_err());
    assert_eq!(guarded.summary().unwrap(), before);
}

#[test]
#[ignore = "release topology performance benchmark; run --ignored --nocapture"]
fn loop_cut_multiple_benchmark() {
    let quad_count = 256usize;
    let vertex_count = (quad_count + 1) * 2;
    let vertices: Vec<_> = (0..=quad_count)
        .flat_map(|i| {
            [
                json!({"id": 2*i + 1, "position": [i as f32, 0.0, 0.0]}),
                json!({"id": 2*i + 2, "position": [i as f32, 1.0, 0.0]}),
            ]
        })
        .collect();
    let faces: Vec<_> = (0..quad_count)
        .map(|i| {
            json!({"id": vertex_count + i + 1,
                "vertices": [2*i+1, 2*i+3, 2*i+4, 2*i+2]})
        })
        .collect();
    let mut mesh: Mesh = serde_json::from_value(json!({
        "name": "multiple loop benchmark", "vertices": vertices, "faces": faces,
        "next_component_id": vertex_count + quad_count + 1,
    }))
    .unwrap();
    mesh.validate().unwrap();
    let start = std::time::Instant::now();
    let change = mesh.loop_cut_multiple(edge(1, 2), 16, 0.2).unwrap();
    let elapsed = start.elapsed();
    let stats = mesh.validate().unwrap();
    assert_eq!(stats.faces, quad_count * 17);
    assert_eq!(change.selected_edges.len(), quad_count * 16);
    assert_eq!(change.edge_chains.len(), quad_count + 1);
    println!(
        "256-quad strip / 16 cuts: {elapsed:?}; {} vertices / {} faces / {} selected edges",
        stats.vertices,
        stats.faces,
        change.selected_edges.len()
    );
}

#[test]
fn command_selection_dry_run_undo_redo_branch_and_save_reopen() {
    let mut scene = scene_with_cube();
    scene
        .execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: vec![edge(1, 2)],
        })
        .unwrap();
    let original = scene.digest().unwrap();
    let cut = Command::LoopCut {
        object_id: ObjectId(1),
        edge: edge(1, 2),
        position: 0.3,
    };
    let dry = scene
        .execute_batch(scene.project_id, scene.revision, vec![cut.clone()], true)
        .unwrap();
    assert_eq!(scene.digest().unwrap(), original);
    let execution = scene.execute(cut.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&dry.results).unwrap(),
        serde_json::to_value(&execution.results).unwrap()
    );
    let CommandResult::TopologyChanged { change, .. } = &execution.results[0] else {
        panic!()
    };
    assert_eq!(scene.selection().edges, change.selected_edges);
    assert!(scene.selection().faces.is_empty());
    let selected = scene.selection().edges.clone();
    let edited = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), original);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), edited);
    assert_eq!(scene.selection().edges, selected);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.digest().unwrap(), edited);
    assert_eq!(reopened.selection(), scene.selection());
    scene.undo().unwrap();
    let branch = scene.execute(cut).unwrap();
    let CommandResult::TopologyChanged {
        change: branched, ..
    } = &branch.results[0]
    else {
        panic!()
    };
    assert!(branched.created_vertices[0] > *change.created_vertices.last().unwrap());
    assert!(!scene.can_redo());
}

#[test]
fn stale_edge_and_failed_batch_never_partially_change_scene() {
    let mut scene = scene_with_cube();
    let original = serde_json::to_value(&scene).unwrap();
    let cut = Command::LoopCut {
        object_id: ObjectId(1),
        edge: edge(1, 2),
        position: 0.5,
    };
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![cut.clone(), cut.clone()],
            false
        )
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    scene.execute(cut).unwrap();
    let edited = serde_json::to_value(&scene).unwrap();
    assert!(matches!(
        scene.execute(Command::SelectEdges {
            object_id: ObjectId(1),
            edges: vec![edge(1, 2)]
        }),
        Err(EzeeError::EdgeNotFound { .. })
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), edited);
}

#[test]
fn schema_one_migrates_without_losing_geometry_identity_or_face_selection() {
    let mut original = scene_with_cube();
    original
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
        })
        .unwrap();
    let mut legacy = serde_json::to_value(&original).unwrap();
    legacy["schema_version"] = json!(1);
    legacy["contents"]["selection"]
        .as_object_mut()
        .unwrap()
        .remove("edges");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.ezee");
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(migrated.project_id, original.project_id);
    assert_eq!(migrated.revision, original.revision);
    assert_eq!(migrated.objects(), original.objects());
    assert_eq!(migrated.selection(), original.selection());
    assert_eq!(migrated.digest().unwrap(), original.digest().unwrap());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap(),
        legacy
    );
}

#[test]
fn rpc_discovers_edges_and_reports_stale_edge_errors() {
    let mut scene = scene_with_cube();
    let read = json!({"jsonrpc":"2.0","id":1,"method":"mesh.edges","params":{"object_id":1}});
    let result = ezee_core::protocol::handle_line(&mut scene, &read.to_string())
        .result
        .unwrap();
    assert_eq!(result["edges"].as_array().unwrap().len(), 12);
    let project_id = scene.project_id;
    let request = |revision| {
        json!({"jsonrpc":"2.0","id":2,"method":"command.execute","params":{
            "project_id":project_id,"expected_revision":revision,"commands":[{
                "command":"mesh.loop_cut","args":{"object_id":1,"edge":{"from":1,"to":2},"position":0.25}
            }]
        }})
    };
    let first = request(scene.revision).to_string();
    assert!(ezee_core::protocol::handle_line(&mut scene, &first)
        .error
        .is_none());
    let stale = request(scene.revision).to_string();
    assert_eq!(
        ezee_core::protocol::handle_line(&mut scene, &stale)
            .error
            .unwrap()
            .data
            .code,
        "edge_not_found"
    );
}
