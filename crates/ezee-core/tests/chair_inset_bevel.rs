//! Geometric acceptance of the chair's raised, rounded seat without changing
//! its four legs, backrest, or surrounding rails.
use ezee_core::{Command, ComponentId, Mesh, ObjectId, Scene};
use glam::DVec3;
use std::collections::BTreeMap;

fn volume(mesh: &Mesh) -> f64 {
    mesh.triangles_renderable()
        .unwrap()
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle
                .positions
                .map(|point| DVec3::from_array(point.map(f64::from)));
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

fn assert_closed_sphere_topology(mesh: &Mesh) {
    let mut incidence = BTreeMap::<(ComponentId, ComponentId), (usize, i32)>::new();
    for face in &mesh.faces {
        for (&a, &b) in face
            .vertices
            .iter()
            .zip(face.vertices.iter().cycle().skip(1))
        {
            let (key, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
            let entry = incidence.entry(key).or_default();
            entry.0 += 1;
            entry.1 += sign;
        }
    }
    assert!(incidence.values().all(|entry| *entry == (2, 0)));
    assert_eq!(mesh.vertices.len() + mesh.faces.len(), incidence.len() + 2);
    assert!(volume(mesh) > 0.0);
    assert_eq!(mesh.validate_renderable().unwrap().boundary_edges, 0);
    assert_eq!(mesh.uv0.len(), mesh.faces.len());
}

#[test]
fn raised_rounded_chair_seat_preserves_support_geometry_and_edit_history() {
    let commands: Vec<Command> = serde_json::from_str(include_str!(
        "../../../examples/modeling-fixtures/chair.json"
    ))
    .unwrap();
    let mut scene = Scene::default();
    for command in &commands[..22] {
        scene.execute(command.clone()).unwrap();
    }
    let original = scene.object(ObjectId(1)).unwrap().mesh.clone();
    assert_closed_sphere_topology(&original);
    let original_volume = volume(&original);
    let mut raised_volume = 0.0;
    for (index, command) in commands.iter().enumerate().skip(22) {
        let before = scene.digest().unwrap();
        let before_mesh = serde_json::to_value(&scene.object(ObjectId(1)).unwrap().mesh).unwrap();
        scene.execute(command.clone()).unwrap();
        if matches!(index + 1, 24 | 26 | 28) {
            let after = scene.digest().unwrap();
            let mesh = scene.object(ObjectId(1)).unwrap().mesh.clone();
            assert_closed_sphere_topology(&mesh);
            for vertex in &original.vertices {
                assert_eq!(mesh.vertex(vertex.id).unwrap(), vertex);
            }
            for face in original
                .faces
                .iter()
                .filter(|face| face.id != ComponentId(62))
            {
                assert_eq!(mesh.face(face.id).unwrap(), face);
                assert_eq!(mesh.uv0.get(&face.id), original.uv0.get(&face.id));
            }
            match index + 1 {
                24 => assert!((volume(&mesh) - original_volume).abs() < 1.0e-6),
                26 => {
                    raised_volume = volume(&mesh);
                    // Insetting the 1.56 m square by 0.08 m leaves a 1.4 m
                    // square. Raising it 0.10 m adds exactly 0.196 m^3.
                    assert!((raised_volume - original_volume - 0.196).abs() < 1.0e-6);
                }
                28 => {
                    let removed_volume = raised_volume - volume(&mesh);
                    assert!(removed_volume > 0.0 && removed_volume < 0.01);
                    // Rounded strips contain intermediate height samples;
                    // merely retaining a flat chamfer would fail this check.
                    let mut heights: Vec<_> = mesh
                        .vertices
                        .iter()
                        .map(|vertex| vertex.position[2])
                        .filter(|height| *height > 0.255001 && *height < 0.279999)
                        .collect();
                    heights.sort_by(f32::total_cmp);
                    heights.dedup_by(|a, b| (*a - *b).abs() < 1.0e-6);
                    assert_eq!(heights.len(), 2);
                }
                _ => unreachable!(),
            }
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), before);
            let restored_mesh =
                serde_json::to_value(&scene.object(ObjectId(1)).unwrap().mesh).unwrap();
            // Undo restores the editable mesh exactly while deliberately retaining
            // the allocator high-water mark so retired IDs are never reused.
            let restored_watermark = restored_mesh["next_component_id"].as_u64().unwrap();
            let before_watermark = before_mesh["next_component_id"].as_u64().unwrap();
            assert!(
                restored_watermark >= before_watermark,
                "undo must retain the component allocator watermark"
            );
            let mut restored_attributes = restored_mesh;
            let mut before_attributes = before_mesh;
            restored_attributes
                .as_object_mut()
                .unwrap()
                .remove("next_component_id");
            before_attributes
                .as_object_mut()
                .unwrap()
                .remove("next_component_id");
            assert_eq!(
                restored_attributes, before_attributes,
                "undo must restore mesh attributes"
            );
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), after);
            assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, mesh);
        }
    }
    let final_mesh = &scene.object(ObjectId(1)).unwrap().mesh;
    assert_closed_sphere_topology(final_mesh);
    let replayed = scene.command_log_file().unwrap().replay().unwrap();
    assert_eq!(replayed.digest().unwrap(), scene.digest().unwrap());
}
