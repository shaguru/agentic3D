use ezee_core::{Command, EvaluationTarget, MirrorAxis, Modifier, ObjectId, Scene};

#[test]
fn destructive_mirror_wire_contract_round_trips() {
    let command: Command = serde_json::from_value(serde_json::json!({
        "command": "mesh.mirror",
        "args": {
            "object_id": 7,
            "axis": "y",
            "merge": true,
            "clipping": true,
            "bisect": true,
            "merge_distance": 0.01
        }
    }))
    .unwrap();
    assert!(matches!(
        command.clone(),
        Command::Mirror {
            object_id: ObjectId(7),
            axis: MirrorAxis::Y,
            merge: true,
            clipping: true,
            bisect: true,
            merge_distance,
        } if (merge_distance - 0.01).abs() < 1.0e-6
    ));
    let encoded = serde_json::to_value(command).unwrap();
    assert_eq!(encoded["command"], "mesh.mirror");
    assert_eq!(encoded["args"]["axis"], "y");
}

fn add_mirror(
    scene: &mut Scene,
    axis: MirrorAxis,
    merge: bool,
    clipping: bool,
    bisect: bool,
) -> u64 {
    scene
        .execute(Command::AddMirror {
            object_id: ObjectId(1),
            name: "Mirror".into(),
            axis,
            merge,
            clipping,
            bisect,
            merge_distance: 0.001,
        })
        .unwrap();
    scene.object(ObjectId(1)).unwrap().modifiers[0].id().0
}

#[test]
fn bisected_cube_mirror_is_closed_symmetric_and_non_destructive() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Mirror cube".into(),
            size: 2.0,
        })
        .unwrap();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let id = add_mirror(&mut scene, MirrorAxis::X, true, true, true);
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.mesh, source);
    assert_eq!(object.modifiers[0].id().0, id);
    let evaluated = object.evaluate(EvaluationTarget::Viewport).unwrap();
    assert_eq!(evaluated.validate().unwrap().boundary_edges, 0);
    assert_eq!(evaluated.vertices.len(), 12);
    assert_eq!(evaluated.faces.len(), 10);
    let xs: Vec<_> = evaluated
        .vertices
        .iter()
        .map(|vertex| vertex.position[0])
        .collect();
    assert!(xs.iter().any(|x| (*x - 1.0).abs() < 1.0e-5));
    assert!(xs.iter().any(|x| (*x + 1.0).abs() < 1.0e-5));
    assert!(xs.iter().any(|x| x.abs() < 1.0e-5));
}

#[test]
fn mirror_axis_and_visibility_round_trip_through_project() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("mirror.ezee");
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Mirror persistence".into(),
            size: 2.0,
        })
        .unwrap();
    add_mirror(&mut scene, MirrorAxis::Z, false, false, false);
    let Modifier::Mirror(mirror) = &scene.object(ObjectId(1)).unwrap().modifiers[0] else {
        panic!("expected mirror")
    };
    assert_eq!(mirror.axis, MirrorAxis::Z);
    assert!(!mirror.merge);
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(
        reopened.object(ObjectId(1)).unwrap().modifiers,
        scene.object(ObjectId(1)).unwrap().modifiers
    );
    assert!(reopened
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .is_ok());
}

#[test]
fn clipping_rejects_a_source_that_crosses_the_plane_without_bisect() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Clipping".into(),
            size: 2.0,
        })
        .unwrap();
    let before = scene.digest().unwrap();
    let error = scene
        .execute(Command::AddMirror {
            object_id: ObjectId(1),
            name: "Clipping".into(),
            axis: MirrorAxis::X,
            merge: true,
            clipping: true,
            bisect: false,
            merge_distance: 0.001,
        })
        .unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(scene.digest().unwrap(), before);
    assert!(scene.object(ObjectId(1)).unwrap().modifiers.is_empty());
}

#[test]
fn destructive_mirror_is_atomic_selects_result_and_supports_undo_redo() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Destructive mirror".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    let before = scene.digest().unwrap();
    let execution = scene
        .execute(Command::Mirror {
            object_id,
            axis: MirrorAxis::X,
            merge: true,
            clipping: true,
            bisect: true,
            merge_distance: 0.001,
        })
        .unwrap();
    assert!(matches!(
        execution.results.as_slice(),
        [ezee_core::CommandResult::TopologyChanged { object_id: id, change }]
            if *id == object_id
                && !change.created_faces.is_empty()
                && !change.created_vertices.is_empty()
                && !change.selected_faces.is_empty()
    ));
    let object = scene.object(object_id).unwrap();
    assert_eq!(object.modifiers.len(), 0);
    assert_eq!(object.mesh.validate().unwrap().boundary_edges, 0);
    assert_eq!(scene.selection().active_object, Some(object_id));
    assert!(!scene.selection().faces.is_empty());
    assert_ne!(scene.digest().unwrap(), before);

    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    assert_eq!(scene.selection().active_object, Some(object_id));
    assert!(!scene.selection().faces.is_empty());
}

#[test]
fn destructive_mirror_rejects_modifiers_and_invalid_arguments_without_mutation() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Destructive mirror guard".into(),
            size: 2.0,
        })
        .unwrap();
    let object_id = ObjectId(1);
    scene
        .execute(Command::AddMirror {
            object_id,
            name: "Existing stack".into(),
            axis: MirrorAxis::X,
            merge: false,
            clipping: false,
            bisect: false,
            merge_distance: 0.001,
        })
        .unwrap();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::Mirror {
            object_id,
            axis: MirrorAxis::X,
            merge: false,
            clipping: false,
            bisect: false,
            merge_distance: 0.001,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    scene.undo().unwrap();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::Mirror {
            object_id,
            axis: MirrorAxis::X,
            merge: true,
            clipping: true,
            bisect: true,
            merge_distance: f32::NAN,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
}
