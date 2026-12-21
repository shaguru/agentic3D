use ezee_core::{Command, ComponentId, EvaluationTarget, Modifier, ObjectId, Scene};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Solidify cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn solidify_closed_cube_produces_two_closed_shells_without_mutating_source() {
    let mut scene = cube();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    scene
        .execute(Command::AddSolidify {
            object_id: ObjectId(1),
            name: "Shell".into(),
            thickness: 0.2,
            offset: 0.0,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let evaluated = object.evaluate(EvaluationTarget::Viewport).unwrap();
    let stats = evaluated.validate().unwrap();
    assert_eq!(object.mesh, source);
    assert_eq!(stats.vertices, 16);
    assert_eq!(stats.faces, 24);
    assert_eq!(stats.boundary_edges, 0);
    assert!(matches!(object.modifiers[0], Modifier::Solidify(_)));
}

#[test]
fn solidify_closes_open_boundary_and_honors_visibility() {
    let mut scene = cube();
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(9)],
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .validate()
            .unwrap()
            .boundary_edges,
        4
    );
    scene
        .execute(Command::AddSolidify {
            object_id: ObjectId(1),
            name: "Open shell".into(),
            thickness: 0.1,
            offset: -1.0,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(
        object
            .evaluate(EvaluationTarget::Render)
            .unwrap()
            .validate()
            .unwrap()
            .boundary_edges,
        0
    );
    let Modifier::Solidify(mut modifier) = object.modifiers[0].clone() else {
        panic!("expected solidify")
    };
    modifier.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Solidify(modifier),
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Viewport)
            .unwrap()
            .vertices
            .len(),
        8
    );
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap()
            .vertices
            .len(),
        16
    );
}

#[test]
fn solidify_rejects_invalid_settings_atomically_and_round_trips() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("solidify.ezee");
    let mut scene = cube();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::AddSolidify {
            object_id: ObjectId(1),
            name: "Invalid".into(),
            thickness: 0.0,
            offset: 0.0,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);
    scene
        .execute(Command::AddSolidify {
            object_id: ObjectId(1),
            name: "Persistent shell".into(),
            thickness: 0.25,
            offset: 0.5,
        })
        .unwrap();
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(
        reopened.object(ObjectId(1)).unwrap().modifiers,
        scene.object(ObjectId(1)).unwrap().modifiers
    );
    assert_eq!(
        reopened
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap()
            .validate()
            .unwrap()
            .boundary_edges,
        0
    );
}
