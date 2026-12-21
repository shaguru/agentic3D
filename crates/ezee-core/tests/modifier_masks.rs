use ezee_core::{
    Command, CommandResult, ComponentId as Id, EdgeRef, EvaluationTarget, Modifier, ObjectId,
    Scene, CURRENT_SCHEMA_VERSION,
};

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}
fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Masked".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene
}
fn add(edges: Vec<EdgeRef>, vertices: Vec<Id>, segments: u32) -> Command {
    Command::AddBevel {
        object_id: ObjectId(1),
        name: "Mask".into(),
        width: 0.2,
        segments,
        profile: 0.5,
        edge_mask: edges,
        vertex_mask: vertices,
    }
}

#[test]
fn edge_and_vertex_masks_match_destructive_kernels_without_changing_source_or_selection() {
    for command in [
        add(vec![edge(2, 6), edge(5, 6), edge(6, 7)], vec![], 4),
        add(vec![], vec![Id(2), Id(6)], 1),
    ] {
        let mut scene = cube();
        scene
            .execute(Command::SelectVertices {
                object_id: ObjectId(1),
                vertex_ids: vec![Id(1)],
            })
            .unwrap();
        let source = scene.object(ObjectId(1)).unwrap().mesh.clone();
        let selection = serde_json::to_value(scene.selection()).unwrap();
        scene.execute(command).unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        let Modifier::Bevel(bevel) = &object.modifiers[0] else {
            panic!("expected bevel")
        };
        let mut expected = source.clone();
        if !bevel.edge_mask.is_empty() {
            expected.bevel_edges(&bevel.edge_mask, 0.2, 4, 0.5).unwrap();
        } else {
            expected
                .bevel_vertices(&bevel.vertex_mask, 0.2, 1, 0.5)
                .unwrap();
        }
        assert_eq!(object.mesh, source);
        assert_eq!(
            object.evaluate(EvaluationTarget::Viewport).unwrap(),
            expected
        );
        assert_eq!(object.evaluate(EvaluationTarget::Render).unwrap(), expected);
        assert_eq!(serde_json::to_value(scene.selection()).unwrap(), selection);
        assert_eq!(expected.validate().unwrap().boundary_edges, 0);
        assert_eq!(expected.uv0.len(), expected.faces.len());
    }
}

#[test]
fn invalid_masks_settings_and_stale_ids_rollback_all_state_and_dry_runs_predict_results() {
    let mut scene = cube();
    let original = serde_json::to_value(&scene).unwrap();
    for command in [
        add(vec![edge(1, 2)], vec![Id(1)], 1),
        add(vec![edge(1, 2), edge(1, 2)], vec![], 1),
        add(vec![], vec![Id(1), Id(1)], 1),
        add(vec![], vec![Id(0)], 1),
        add(vec![edge(1, 999)], vec![], 4),
        add(vec![], vec![Id(999)], 1),
        add(vec![], vec![Id(1)], 4),
    ] {
        assert!(scene.execute(command).is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    }
    let command = add(
        vec![
            EdgeRef {
                from: Id(6),
                to: Id(2),
            },
            edge(5, 6),
        ],
        vec![],
        3,
    );
    let predicted = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    let actual = scene
        .execute_batch(scene.project_id, scene.revision, vec![command], false)
        .unwrap();
    assert_eq!(
        serde_json::to_value(predicted.results).unwrap(),
        serde_json::to_value(actual.results).unwrap()
    );
    let Modifier::Bevel(bevel) = &scene.object(ObjectId(1)).unwrap().modifiers[0] else {
        panic!("expected bevel")
    };
    assert_eq!(bevel.edge_mask, vec![edge(2, 6), edge(5, 6)]);
    let good = serde_json::to_value(&scene).unwrap();
    let mut invalid = bevel.clone();
    invalid.vertex_mask = vec![Id(1)];
    assert!(scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Bevel(invalid)
        })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), good);
}

#[test]
fn render_only_mask_blocks_invalid_source_edits_and_reorder_while_visibility_is_explicit() {
    let mut scene = cube();
    scene.execute(add(vec![edge(1, 2)], vec![], 4)).unwrap();
    let Modifier::Bevel(bevel) = &scene.object(ObjectId(1)).unwrap().modifiers[0] else {
        panic!("expected bevel")
    };
    let mut bevel = bevel.clone();
    bevel.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Bevel(bevel.clone()),
        })
        .unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluated_mesh()
            .unwrap()
            .vertices
            .len(),
        8
    );
    assert!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap()
            .vertices
            .len()
            > 8
    );
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute(Command::DeleteVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![Id(1)]
        })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    // A non-destructive second operation is valid on the render input, but
    // moving it first destroys the earlier mask's source edge references.
    bevel.show_viewport = true;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier: Modifier::Bevel(bevel),
        })
        .unwrap();
    let result = scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Suffix".into(),
            width: 0.01,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let CommandResult::ModifierChanged { modifier_id, .. } = result.results[0] else {
        panic!("modifier ID");
    };
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute(Command::MoveModifier {
            object_id: ObjectId(1),
            modifier_id,
            index: 0
        })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
}

#[test]
fn masks_survive_prefix_apply_history_save_and_schema_eight_migration() {
    let mut scene = cube();
    scene.execute(add(vec![edge(1, 2)], vec![], 1)).unwrap();
    let first = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
    // The opposite top edge survives the first modifier, so suffix references
    // remain valid when that prefix is baked into the source mesh.
    scene.execute(add(vec![edge(7, 8)], vec![], 1)).unwrap();
    let expected = scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap();
    let before = scene.digest().unwrap();
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: first,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap(),
        expected
    );
    assert_eq!(scene.object(ObjectId(1)).unwrap().modifiers.len(), 1);
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    scene.redo().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("masked.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert_eq!(
        reopened
            .object(ObjectId(1))
            .unwrap()
            .evaluated_mesh()
            .unwrap(),
        expected
    );

    let mut old = cube();
    old.execute(add(vec![], vec![], 1)).unwrap();
    let mut legacy = serde_json::to_value(&old).unwrap();
    legacy["schema_version"] = 8.into();
    let data = legacy
        .pointer_mut("/contents/objects/1/modifiers/0/data")
        .unwrap()
        .as_object_mut()
        .unwrap();
    data.remove("edge_mask");
    data.remove("vertex_mask");
    let bytes = serde_json::to_vec(&legacy).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(migrated.objects(), old.objects());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
