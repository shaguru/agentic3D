use ezee_core::{
    Command, CommandResult, ComponentId as Id, ComponentTargets, EdgeRef, EvaluationTarget, Mesh,
    ObjectId, Scene, ShapeKeyVertex, Transform, TransformSpace,
};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Components".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn deleting_faces_keeps_surviving_ids_uvs_and_allocator() {
    let mut mesh = Mesh::cube("UV box", 2.0).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    let source = mesh.clone();
    let change = mesh.delete_faces(&[Id(10)]).unwrap();
    assert_eq!(change.removed_faces, vec![Id(10)]);
    assert!(change.removed_vertices.is_empty());
    assert!(change.removed_edges.is_empty()); // rim edges still belong to side faces
    assert!(change.created_faces.is_empty());
    assert_eq!(mesh.vertices, source.vertices);
    for face in &mesh.faces {
        assert_eq!(face, source.face(face.id).unwrap());
        assert_eq!(mesh.uv0[&face.id], source.uv0[&face.id]);
    }
    assert!(!mesh.uv0.contains_key(&Id(10)));
    let before = serde_json::to_value(&source).unwrap();
    let after = serde_json::to_value(&mesh).unwrap();
    assert_eq!(before["next_component_id"], after["next_component_id"]);
    assert_eq!(mesh.validate().unwrap().boundary_edges, 4);
    let faces: Vec<_> = mesh.faces.iter().map(|f| f.id).collect();
    let change = mesh.delete_faces(&faces).unwrap();
    assert_eq!(change.removed_vertices.len(), 8);
    assert_eq!(change.removed_edges.len(), 12);
    assert!(mesh.vertices.is_empty() && mesh.faces.is_empty() && mesh.uv0.is_empty());
    assert_eq!(mesh.validate().unwrap().triangles, 0);
}

#[test]
fn deleting_edges_and_vertices_reports_incident_faces_and_cleanup() {
    let source = Mesh::cube("Cube", 2.0).unwrap();
    let edge = EdgeRef::new(Id(1), Id(2)).unwrap();
    let mut mesh = source.clone();
    let change = mesh
        .delete_edges(&[EdgeRef {
            from: Id(2),
            to: Id(1),
        }])
        .unwrap();
    assert_eq!(change.removed_faces, vec![Id(9), Id(11)]);
    assert_eq!(change.removed_edges, vec![edge]);
    assert!(change.removed_vertices.is_empty());
    assert_eq!(mesh.validate().unwrap().boundary_edges, 6);
    let mut mesh = source.clone();
    let change = mesh.delete_vertices(&[Id(1)]).unwrap();
    assert_eq!(change.removed_faces, vec![Id(9), Id(11), Id(13)]);
    assert_eq!(change.removed_vertices, vec![Id(1)]);
    assert_eq!(change.removed_edges.len(), 3);
    assert!(mesh.vertex(Id(1)).is_err());
    assert_eq!(mesh.validate().unwrap().faces, 3);
    let mut fixture = serde_json::to_value(&source).unwrap();
    fixture["vertices"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"id":15, "position":[5.0, 0.0, 0.0]}));
    fixture["next_component_id"] = 16.into();
    let mut loose: Mesh = serde_json::from_value(fixture).unwrap();
    let change = loose.delete_vertices(&[Id(15)]).unwrap();
    assert_eq!(change.removed_vertices, vec![Id(15)]);
    assert!(change.removed_faces.is_empty());
    assert_eq!(loose.faces, source.faces);
    assert_eq!(loose.vertices, source.vertices);
}

#[test]
fn invalid_deletions_and_non_manifold_results_leave_the_mesh_unchanged() {
    let mut mesh = Mesh::cube("Cube", 2.0).unwrap();
    let before = mesh.clone();
    for ids in [
        vec![],
        vec![Id(999)],
        vec![Id(10), Id(10)],
        vec![Id(10), Id(999)],
    ] {
        assert!(mesh.delete_faces(&ids).is_err());
        assert_eq!(mesh, before);
    }
    for ids in [
        vec![],
        vec![Id(999)],
        vec![Id(1), Id(1)],
        vec![Id(1), Id(999)],
    ] {
        assert!(mesh.delete_vertices(&ids).is_err());
        assert_eq!(mesh, before);
    }
    let edge = EdgeRef::new(Id(1), Id(2)).unwrap();
    for edges in [
        vec![],
        vec![EdgeRef::new(Id(1), Id(7)).unwrap()],
        vec![edge, edge],
    ] {
        assert!(mesh.delete_edges(&edges).is_err());
        assert_eq!(mesh, before);
    }
    // Deleting alternating faces of a four-face fan creates a bow-tie vertex.
    let cut = mesh
        .loop_cut(EdgeRef::new(Id(1), Id(2)).unwrap(), 0.5)
        .unwrap();
    let vertex = cut.created_vertices[0];
    let half = mesh.half_edges().unwrap();
    let first = half.iter().position(|h| h.from == vertex).unwrap();
    let next = half[half[first].previous].twin.unwrap();
    let opposite = half[half[next].previous].twin.unwrap();
    let snapshot = mesh.clone();
    assert!(mesh
        .delete_faces(&[half[first].face, half[opposite].face])
        .is_err());
    assert_eq!(mesh, snapshot);
}

#[test]
fn component_commands_preserve_dry_run_history_save_and_stale_reference_guards() {
    let mut scene = cube();
    scene
        .execute(Command::SelectVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![Id(1), Id(1)],
        })
        .unwrap();
    assert_eq!(scene.selection().vertices, vec![Id(1)]);
    let before = serde_json::to_value(&scene).unwrap();
    let digest = scene.digest().unwrap();
    let command = Command::DeleteVertices {
        object_id: ObjectId(1),
        vertex_ids: vec![Id(1)],
    };
    let preview = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    let result = scene.execute(command.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&preview.results).unwrap(),
        serde_json::to_value(&result.results).unwrap()
    );
    assert_eq!(scene.selection().active_object, Some(ObjectId(1)));
    assert!(scene.selection().vertices.is_empty());
    let edited = serde_json::to_value(&scene).unwrap();
    assert!(scene.execute(command).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), edited);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("components.ezee");
    scene.save(&path).unwrap();
    assert_eq!(
        Scene::open(&path).unwrap().digest().unwrap(),
        scene.digest().unwrap()
    );
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    assert_eq!(scene.selection().vertices, vec![Id(1)]);
    scene.redo().unwrap();
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .vertex(Id(1))
        .is_err());
}

#[test]
fn component_transform_moves_shared_selection_without_changing_topology_or_uvs() {
    let mut scene = cube();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    let before = scene.object(ObjectId(1)).unwrap().clone();
    let result = scene
        .execute(Command::TransformComponents {
            object_id: ObjectId(1),
            targets: ComponentTargets {
                faces: vec![Id(10)],
                ..Default::default()
            },
            transform: Transform {
                translation: [0.0, 0.0, 0.5],
                ..Default::default()
            },
            space: TransformSpace::Local,
            pivot: Some([0.0, 0.0, 0.0]),
        })
        .unwrap();
    let CommandResult::GeometryChanged {
        vertex_ids,
        face_ids,
        pivot,
        ..
    } = &result.results[0]
    else {
        panic!("wrong result")
    };
    assert_eq!(vertex_ids.len(), 4);
    assert_eq!(face_ids, &vec![Id(10), Id(11), Id(12), Id(13), Id(14)]);
    assert_eq!(*pivot, [0.0, 0.0, 0.0]);
    let after = scene.object(ObjectId(1)).unwrap().clone();
    assert_eq!(after.mesh.faces, before.mesh.faces);
    assert_eq!(after.mesh.uv0, before.mesh.uv0);
    assert_eq!(
        after
            .mesh
            .vertices
            .iter()
            .filter(|v| v.position[2] > 1.0)
            .count(),
        4
    );
    assert_eq!(
        after
            .mesh
            .vertices
            .iter()
            .filter(|v| v.position[2] < 0.0)
            .count(),
        4
    );
    scene.undo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap(), &before);
    scene.redo().unwrap();
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().mesh.faces,
        after.mesh.faces
    );
}

#[test]
fn component_transform_unions_edge_and_face_targets_and_updates_shape_keys() {
    let mut scene = cube();
    let key = scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Pose".into(),
        })
        .unwrap();
    let key_id = match key.results[0] {
        CommandResult::AnimationChanged {
            shape_key_id: Some(id),
            ..
        } => id,
        _ => panic!(),
    };
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: key_id,
            vertices: vec![ShapeKeyVertex {
                vertex_id: Id(1),
                position: [-1.0, -1.0, -2.0],
            }],
        })
        .unwrap();
    let before = scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .vertices
        .iter()
        .find(|v| v.id == Id(1))
        .unwrap()
        .position;
    scene
        .execute(Command::TransformComponents {
            object_id: ObjectId(1),
            targets: ComponentTargets {
                edges: vec![EdgeRef::new(Id(1), Id(2)).unwrap()],
                faces: vec![Id(10)],
                ..Default::default()
            },
            transform: Transform {
                scale: [2.0, 1.0, 1.0],
                ..Default::default()
            },
            space: TransformSpace::Local,
            pivot: Some([0.0, 0.0, 0.0]),
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(
        object.mesh.vertex(Id(1)).unwrap().position,
        [before[0] * 2.0, before[1], before[2]]
    );
    assert_eq!(
        object.shape_keys[0].vertices[0].position,
        [-2.0, -1.0, -2.0]
    );
    assert_eq!(object.mesh.faces.len(), 6);
}

#[test]
fn component_transform_rejects_duplicate_or_empty_targets_atomically() {
    let mut scene = cube();
    let before = serde_json::to_value(&scene).unwrap();
    for targets in [
        ComponentTargets::default(),
        ComponentTargets {
            vertices: vec![Id(1), Id(1)],
            ..Default::default()
        },
        ComponentTargets {
            faces: vec![Id(10), Id(10)],
            ..Default::default()
        },
    ] {
        assert!(scene
            .execute(Command::TransformComponents {
                object_id: ObjectId(1),
                targets,
                transform: Transform::default(),
                space: TransformSpace::Local,
                pivot: None
            })
            .is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    }
}

#[test]
fn deletion_rolls_back_for_shape_keys_and_render_only_modifier_failures() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Bevel".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
    let ezee_core::Modifier::Bevel(bevel) = &mut modifier else {
        panic!("expected bevel")
    };
    bevel.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier,
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let error = scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
        })
        .unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    let mut scene = cube();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Shape".into(),
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    for command in [
        Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
        },
        Command::DeleteEdges {
            object_id: ObjectId(1),
            edges: vec![EdgeRef::new(Id(1), Id(2)).unwrap()],
        },
        Command::DeleteVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![Id(1)],
        },
    ] {
        assert!(scene.execute(command).is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    }
}

#[test]
fn schema_seven_adds_empty_vertex_selection_without_rewriting_the_file() {
    let mut scene = cube();
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![Id(10)],
        })
        .unwrap();
    let mut legacy = serde_json::to_value(&scene).unwrap();
    legacy["schema_version"] = 7.into();
    legacy["contents"]["selection"]
        .as_object_mut()
        .unwrap()
        .remove("vertices");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.ezee");
    let bytes = serde_json::to_vec_pretty(&legacy).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(migrated.selection().faces, vec![Id(10)]);
    assert!(migrated.selection().vertices.is_empty());
    assert_eq!(
        migrated
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Viewport)
            .unwrap(),
        scene.object(ObjectId(1)).unwrap().mesh
    );
}
