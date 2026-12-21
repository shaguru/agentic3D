use ezee_core::{Command, EvaluationTarget, Modifier, ObjectId, Scene, Transform};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Array cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn array_duplicates_source_without_mutating_it() {
    let mut scene = cube();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Linear array".into(),
            count: 3,
            offset: [2.5, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.mesh, source);
    let evaluated = object.evaluate(EvaluationTarget::Viewport).unwrap();
    let stats = evaluated.validate().unwrap();
    assert_eq!(stats.vertices, 24);
    assert_eq!(stats.faces, 18);
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(evaluated.uv0, source.uv0);
    assert_eq!(object.modifiers.len(), 1);
    assert!(matches!(object.modifiers[0], Modifier::Array(_)));
}

#[test]
fn array_applies_repeated_object_transform_and_visibility() {
    let mut scene = cube();
    let object_offset = Transform {
        translation: [2.5, 0.0, 0.0],
        ..Transform::default()
    };
    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Object-step array".into(),
            count: 3,
            offset: [0.0; 3],
            object_offset,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let evaluated = object.evaluate(EvaluationTarget::Viewport).unwrap();
    assert!(evaluated
        .vertices
        .iter()
        .any(|vertex| (vertex.position[0] - 3.5).abs() < 1.0e-5));
    let Modifier::Array(array) = &object.modifiers[0] else {
        panic!("expected array")
    };
    assert_eq!(array.count, 3);
    assert_eq!(array.object_offset.translation, [2.5, 0.0, 0.0]);

    let mut hidden = array.clone();
    hidden.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Array(hidden),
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
        24
    );
}

#[test]
fn array_validation_failure_is_atomic_and_persists() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("array.ezee");
    let mut scene = cube();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Invalid".into(),
            count: 0,
            offset: [1.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);

    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Persistent array".into(),
            count: 2,
            offset: [2.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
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
            .faces
            .len(),
        12
    );
}
