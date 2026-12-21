use ezee_core::{Command, CommandResult, EvaluationTarget, Modifier, ObjectId, Scene};

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Subdivision cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

#[test]
fn subdivision_is_non_destructive_and_matches_catmull_clark_counts() {
    let mut scene = cube();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Subdivision".into(),
            levels: 1,
            render_levels: 2,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.mesh, source);
    let viewport = object.evaluate(EvaluationTarget::Viewport).unwrap();
    let viewport_stats = viewport.validate_renderable().unwrap();
    assert_eq!((viewport_stats.vertices, viewport_stats.faces), (26, 24));
    assert_eq!(viewport_stats.boundary_edges, 0);
    assert_eq!(viewport.uv0.len(), viewport.faces.len());
    assert!(viewport.uv0.values().all(|corners| corners
        .iter()
        .all(|uv| uv.iter().all(|value| value.is_finite()))));
    let render = object.evaluate(EvaluationTarget::Render).unwrap();
    let render_stats = render.validate_renderable().unwrap();
    assert_eq!((render_stats.vertices, render_stats.faces), (98, 96));
    assert_eq!(render_stats.boundary_edges, 0);
    assert!(matches!(object.modifiers[0], Modifier::Subdivision(_)));
}

#[test]
fn subdivision_preserves_boundary_and_visibility_targets() {
    let mut scene = cube();
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(9)],
        })
        .unwrap();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Open subdivision".into(),
            levels: 1,
            render_levels: 0,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let viewport = object.evaluate(EvaluationTarget::Viewport).unwrap();
    assert_eq!(viewport.validate_renderable().unwrap().boundary_edges, 8);
    assert_eq!(
        object
            .evaluate(EvaluationTarget::Render)
            .unwrap()
            .faces
            .len(),
        5
    );
    let Modifier::Subdivision(mut modifier) = object.modifiers[0].clone() else {
        panic!("expected subdivision")
    };
    modifier.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Subdivision(modifier),
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Viewport)
            .unwrap()
            .faces
            .len(),
        5
    );
}

#[test]
fn subdivision_refines_an_all_triangle_shell_after_solidify() {
    let mut scene = cube();
    scene
        .execute(Command::DeleteFaces {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(9)],
        })
        .unwrap();
    scene
        .execute(Command::AddSolidify {
            object_id: ObjectId(1),
            name: "Shell".into(),
            thickness: 0.1,
            offset: 0.0,
        })
        .unwrap();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Triangle subdivision".into(),
            levels: 1,
            render_levels: 1,
        })
        .unwrap();
    let evaluated = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap();
    let stats = evaluated.validate_renderable().unwrap();
    assert_eq!(stats.boundary_edges, 0);
    assert_eq!(stats.faces, 112);
    assert!(evaluated.faces.iter().all(|face| face.vertices.len() == 3));
}

#[test]
fn subdivision_prefix_apply_bakes_renderable_quads_and_clears_the_stack() {
    let mut scene = cube();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Apply subdivision".into(),
            levels: 1,
            render_levels: 1,
        })
        .unwrap();
    let expected = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Viewport)
        .unwrap();
    let modifier_id = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
    let applied = scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    let CommandResult::ModifierApplied { mesh, .. } = &applied.results[0] else {
        panic!("expected modifier apply result")
    };
    assert_eq!(mesh.faces, expected.faces.len());
    assert!(scene.object(ObjectId(1)).unwrap().modifiers.is_empty());
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, expected);
    let directory = tempfile::tempdir().unwrap();
    scene
        .save_new(directory.path().join("applied.ezee"))
        .unwrap();
}

#[test]
fn subdivision_rejects_invalid_levels_atomically_and_round_trips() {
    let mut scene = cube();
    let before = scene.digest().unwrap();
    assert!(scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Invalid".into(),
            levels: 5,
            render_levels: 0,
        })
        .is_err());
    assert_eq!(scene.digest().unwrap(), before);

    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Persistent".into(),
            levels: 1,
            render_levels: 1,
        })
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("subdivision.ezee");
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
        24
    );

    let mut legacy = serde_json::to_value(&scene).unwrap();
    legacy["schema_version"] = 10.into();
    let legacy_path = directory.path().join("schema-10.ezee");
    let bytes = serde_json::to_vec(&legacy).unwrap();
    std::fs::write(&legacy_path, &bytes).unwrap();
    let migrated = Scene::open(&legacy_path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(std::fs::read(&legacy_path).unwrap(), bytes);
}
