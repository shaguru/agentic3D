use ezee_core::{Command, CommandResult, ComponentId, EdgeRef, EzeeError, Mesh, ObjectId, Scene};
use serde_json::json;
use std::collections::BTreeSet;

fn assert_outward(mesh: &Mesh) {
    let stats = mesh.validate().unwrap();
    assert_eq!(stats.boundary_edges, 0, "primitive should be closed");
    for face in &mesh.faces {
        let center = mesh
            .positions(face)
            .unwrap()
            .into_iter()
            .sum::<glam::Vec3>()
            / face.vertices.len() as f32;
        assert!(
            mesh.normal(face).unwrap().dot(center) > 0.0,
            "face {} inward",
            face.id.0
        );
        assert_eq!(mesh.uv0.get(&face.id).unwrap().len(), face.vertices.len());
    }
}

#[test]
fn plane_grid_has_positive_z_winding_and_uvs() {
    let mesh = Mesh::plane("Grid", 4.0, 2.0, 2, 1).unwrap();
    let stats = mesh.validate().unwrap();
    assert_eq!(
        (stats.vertices, stats.faces, stats.boundary_edges),
        (6, 2, 6)
    );
    assert!(mesh
        .faces
        .iter()
        .all(|face| mesh.normal(face).unwrap().z > 0.99));
}

#[test]
fn capped_cylinder_is_closed_and_outward() {
    let mesh = Mesh::cylinder("Cylinder", 1.0, 2.0, 12, 2, true).unwrap();
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (36, 26));
    assert_outward(&mesh);
}

#[test]
fn uv_sphere_is_closed_and_outward() {
    let mesh = Mesh::uv_sphere("Sphere", 1.0, 12, 6).unwrap();
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (62, 72));
    assert_outward(&mesh);
}

#[test]
fn primitive_bounds_are_atomic_and_reject_invalid_values() {
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            Mesh::plane("bad", bad, 1.0, 1, 1),
            Err(EzeeError::InvalidArgument(_))
        ));
        assert!(matches!(
            Mesh::plane("bad", 1.0, bad, 1, 1),
            Err(EzeeError::InvalidArgument(_))
        ));
        assert!(matches!(
            Mesh::cylinder("bad", bad, 1.0, 8, 1, true),
            Err(EzeeError::InvalidArgument(_))
        ));
        assert!(matches!(
            Mesh::cylinder("bad", 1.0, bad, 8, 1, true),
            Err(EzeeError::InvalidArgument(_))
        ));
        assert!(matches!(
            Mesh::uv_sphere("bad", bad, 8, 4),
            Err(EzeeError::InvalidArgument(_))
        ));
    }
    for count in [0, 65, u32::MAX] {
        assert!(Mesh::plane("bad", 1.0, 1.0, count, 1).is_err());
        assert!(Mesh::plane("bad", 1.0, 1.0, 1, count).is_err());
        assert!(Mesh::cylinder("bad", 1.0, 1.0, 8, count, true).is_err());
    }
    for count in [0, 1, 2, 129, u32::MAX] {
        assert!(Mesh::cylinder("bad", 1.0, 1.0, count, 1, true).is_err());
        assert!(Mesh::uv_sphere("bad", 1.0, count, 4).is_err());
    }
    for count in [0, 1, 65, u32::MAX] {
        assert!(Mesh::uv_sphere("bad", 1.0, 8, count).is_err());
    }
}

#[test]
fn counts_at_minimum_and_maximum_create_valid_topology() {
    let plane = Mesh::plane("dense plane", 2.0, 2.0, 64, 64).unwrap();
    assert_eq!(plane.vertices.len(), 65 * 65);
    let cylinder = Mesh::cylinder("dense cylinder", 1.0, 2.0, 128, 64, true).unwrap();
    assert_eq!(cylinder.faces.len(), 128 * 64 + 2);
    assert_eq!(cylinder.validate().unwrap().boundary_edges, 0);
    let sphere = Mesh::uv_sphere("dense sphere", 1.0, 128, 64).unwrap();
    assert_eq!(sphere.faces.len(), 128 * 64);
    assert_eq!(sphere.validate().unwrap().boundary_edges, 0);
    assert_outward(&Mesh::cylinder("triangle cylinder", 1.0, 2.0, 3, 1, true).unwrap());
    assert_outward(&Mesh::uv_sphere("minimal sphere", 1.0, 3, 2).unwrap());
}

#[test]
fn all_component_ids_are_unique_contiguous_and_repeatable() {
    for mesh in [
        Mesh::plane("Plane", 2.0, 3.0, 3, 2).unwrap(),
        Mesh::cylinder("Cylinder", 1.0, 2.0, 8, 2, true).unwrap(),
        Mesh::uv_sphere("Sphere", 1.0, 8, 4).unwrap(),
    ] {
        let ids: BTreeSet<_> = mesh
            .vertices
            .iter()
            .map(|v| v.id.0)
            .chain(mesh.faces.iter().map(|f| f.id.0))
            .collect();
        assert_eq!(
            ids,
            (1..=(mesh.vertices.len() + mesh.faces.len()) as u64).collect()
        );
        assert!(mesh
            .uv0
            .values()
            .flatten()
            .all(|uv| uv.iter().all(|v| (0.0..=1.0).contains(v))));
    }
    assert_eq!(
        Mesh::uv_sphere("same", 2.0, 24, 12).unwrap(),
        Mesh::uv_sphere("same", 2.0, 24, 12).unwrap()
    );
}

#[test]
fn cylinder_cap_uvs_and_side_seam_are_explicit_and_open_variant_is_valid() {
    let open = Mesh::cylinder("open", 1.0, 2.0, 8, 1, false).unwrap();
    assert_eq!((open.vertices.len(), open.faces.len()), (16, 8));
    assert_eq!(open.validate().unwrap().boundary_edges, 16);
    let first = &open.uv0[&open.faces[0].id];
    let last = &open.uv0[&open.faces[7].id];
    assert_eq!(first[0][0], 0.0);
    assert_eq!(last[1][0], 1.0);
    assert_eq!(open.faces[0].vertices[0], open.faces[7].vertices[1]);
    let closed = Mesh::cylinder("closed", 1.0, 2.0, 8, 1, true).unwrap();
    assert!(closed.normal(&closed.faces[8]).unwrap().z < -0.99);
    assert!(closed.normal(&closed.faces[9]).unwrap().z > 0.99);
}

fn primitive_commands() -> Vec<Command> {
    vec![
        Command::CreatePlane {
            name: "Grid".into(),
            width: 4.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 1,
        },
        Command::CreateCylinder {
            name: "Cylinder".into(),
            radius: 1.0,
            depth: 2.0,
            segments: 12,
            height_segments: 2,
            capped: true,
        },
        Command::CreateUvSphere {
            name: "Sphere".into(),
            radius: 1.0,
            segments: 12,
            rings: 6,
        },
    ]
}

#[test]
fn primitive_transaction_dry_run_history_replay_and_reopen_preserve_ids_and_uvs() {
    let base = Scene::default();
    let mut scene = base.clone();
    let before = serde_json::to_value(&scene).unwrap();
    let dry = scene
        .execute_batch(scene.project_id, scene.revision, primitive_commands(), true)
        .unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert!(!scene.can_undo());
    let result = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            primitive_commands(),
            false,
        )
        .unwrap();
    assert_eq!(
        serde_json::to_value(dry.results).unwrap(),
        serde_json::to_value(result.results).unwrap()
    );
    assert_eq!(scene.selection().active_object, Some(ObjectId(3)));
    assert_eq!(scene.objects().len(), 3);
    let digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.objects().len(), 0);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("primitives.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), digest);
    let mut replay = base;
    replay
        .replay_command_log(&scene.command_log_file().unwrap(), false)
        .unwrap();
    assert_eq!(replay.digest().unwrap(), digest);
}

#[test]
fn invalid_primitive_batches_preserve_ids_selection_history_and_journal() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "existing".into(),
            size: 2.0,
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let mut commands = primitive_commands();
    commands.push(Command::CreateUvSphere {
        name: "bad".into(),
        radius: 1.0,
        segments: 2,
        rings: 6,
    });
    assert!(scene
        .execute_batch(scene.project_id, scene.revision, commands, false)
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    let result = scene.execute(primitive_commands().remove(0)).unwrap();
    assert!(matches!(
        result.results[0],
        CommandResult::ObjectCreated { id: ObjectId(2) }
    ));
    scene.undo().unwrap();
    let branched = scene.execute(primitive_commands().remove(1)).unwrap();
    assert!(matches!(
        branched.results[0],
        CommandResult::ObjectCreated { id: ObjectId(3) }
    ));
}

#[test]
fn serde_defaults_and_schemas_match_creation_contract() {
    let plane: Command = serde_json::from_value(
        json!({"command":"scene.create_plane", "args":{"name":"Plane","width":2.0,"length":2.0}}),
    )
    .unwrap();
    assert!(matches!(
        plane,
        Command::CreatePlane {
            segments_x: 1,
            segments_y: 1,
            ..
        }
    ));
    let cylinder: Command = serde_json::from_value(json!({"command":"scene.create_cylinder", "args":{"name":"Cylinder","radius":1.0,"depth":2.0}})).unwrap();
    assert!(matches!(
        cylinder,
        Command::CreateCylinder {
            segments: 32,
            height_segments: 1,
            capped: true,
            ..
        }
    ));
    let sphere: Command = serde_json::from_value(
        json!({"command":"scene.create_uv_sphere", "args":{"name":"Sphere","radius":1.0}}),
    )
    .unwrap();
    assert!(matches!(
        sphere,
        Command::CreateUvSphere {
            segments: 32,
            rings: 16,
            ..
        }
    ));
}

#[test]
fn primitives_are_editable_and_keep_uvs_through_modeling() {
    let mut plane = Mesh::plane("editable", 2.0, 2.0, 1, 1).unwrap();
    let cap = plane.extrude_faces(&[plane.faces[0].id], 0.5).unwrap();
    assert_eq!(cap.selected_faces.len(), 1);
    assert_eq!(plane.uv0.len(), plane.faces.len());
    let mut cylinder = Mesh::cylinder("editable", 1.0, 2.0, 8, 1, true).unwrap();
    let edge = EdgeRef::new(ComponentId(1), ComponentId(9)).unwrap();
    let change = cylinder.loop_cut(edge, 0.25).unwrap();
    assert_eq!(change.selected_edges.len(), 8);
    assert_eq!(cylinder.validate().unwrap().boundary_edges, 0);
    assert_eq!(cylinder.uv0.len(), cylinder.faces.len());
}
