use ezee_core::{
    Command, ComponentId as Id, EdgeRef, EvaluationTarget, EzeeError, Mesh, MiterMode, Modifier,
    ObjectId, Scene,
};

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}

fn corner() -> Vec<EdgeRef> {
    vec![edge(1, 2), edge(1, 4), edge(1, 5)]
}

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Options".into(),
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

#[test]
fn auto_and_patch_keep_exact_legacy_geometry_ids_attributes_and_results() {
    let mut source = Mesh::cube("Source", 2.0).unwrap();
    source.project_uv0_box(1.0).unwrap();
    for segments in [1, 4] {
        let expected = source.bevel_all_edges(0.2, segments, 0.5).unwrap();
        let mut selected = source.clone();
        let expected_change = selected.bevel_edges(&corner(), 0.2, segments, 0.5).unwrap();
        for miter in [MiterMode::Auto, MiterMode::Patch] {
            for clamp in [false, true] {
                let (mesh, width) = source
                    .bevel_all_edges_with_options(0.2, segments, 0.5, miter, clamp)
                    .unwrap();
                assert_eq!(width, 0.2);
                assert_eq!(mesh, expected);
                let mut mesh = source.clone();
                let (change, width) = mesh
                    .bevel_edges_with_options(&corner(), 0.2, segments, 0.5, miter, clamp)
                    .unwrap();
                assert_eq!(width, 0.2);
                assert_eq!(
                    serde_json::to_value(&change).unwrap(),
                    serde_json::to_value(&expected_change).unwrap()
                );
                assert_eq!(mesh, selected);
            }
        }
    }
}

#[test]
fn sharp_retains_a_closed_plane_intersection_instead_of_the_corner_patch() {
    let source = Mesh::cube("Sharp", 2.0).unwrap();
    for segments in [1, 4] {
        let mut patch = source.clone();
        let mut sharp = source.clone();
        patch
            .bevel_edges_with_options(&corner(), 0.2, segments, 0.5, MiterMode::Patch, false)
            .unwrap();
        let reversed: Vec<_> = corner()
            .into_iter()
            .rev()
            .map(|e| EdgeRef {
                from: e.to,
                to: e.from,
            })
            .collect();
        sharp
            .bevel_edges_with_options(&reversed, 0.2, segments, 0.5, MiterMode::Sharp, false)
            .unwrap();
        assert_ne!(sharp, patch);
        assert_eq!(sharp.validate().unwrap().boundary_edges, 0);
        assert_eq!(patch.validate().unwrap().boundary_edges, 0);
        let mut ordered = source.clone();
        ordered
            .bevel_edges_with_options(&corner(), 0.2, segments, 0.5, MiterMode::Sharp, false)
            .unwrap();
        assert_eq!(sharp, ordered);
        let (all_sharp, _) = source
            .bevel_all_edges_with_options(0.2, segments, 0.5, MiterMode::Sharp, false)
            .unwrap();
        assert_eq!(all_sharp.validate().unwrap().boundary_edges, 0);
        assert_ne!(
            all_sharp,
            source.bevel_all_edges(0.2, segments, 0.5).unwrap()
        );
    }
}

#[test]
fn clamp_uniformly_reduces_only_oversized_width_with_deterministic_clearance() {
    for segments in [1, 4] {
        for miter in [MiterMode::Auto, MiterMode::Sharp] {
            let source = Mesh::cube("Clamp", 2.0).unwrap();
            assert!(source
                .bevel_all_edges_with_options(2.0, segments, 0.5, miter, false)
                .is_err());
            let started = std::time::Instant::now();
            let (clamped, width) = source
                .bevel_all_edges_with_options(2.0, segments, 0.5, miter, true)
                .unwrap();
            eprintln!(
                "clamp {segments}/{miter:?}: {:?}, width {width}",
                started.elapsed()
            );
            assert!(width > 0.1 && width < 2.0);
            assert_eq!(clamped.validate().unwrap().boundary_edges, 0);
            let (exact, unchanged) = source
                .bevel_all_edges_with_options(width, segments, 0.5, miter, false)
                .unwrap();
            assert_eq!(unchanged, width);
            assert_eq!(clamped, exact);
            let (repeated, repeated_width) = source
                .bevel_all_edges_with_options(2.0, segments, 0.5, miter, true)
                .unwrap();
            assert_eq!(width, repeated_width);
            assert_eq!(clamped, repeated);
            let mut selected = source.clone();
            let (change, actual) = selected
                .bevel_edges_with_options(&corner(), 2.0, segments, 0.5, miter, true)
                .unwrap();
            assert!(!change.created_faces.is_empty());
            assert!(actual < 2.0);
            assert_eq!(selected.validate().unwrap().boundary_edges, 0);
        }
    }
}

#[test]
fn clamp_keeps_invalid_targets_parameters_unsupported_edges_and_allocators_atomic() {
    let source = Mesh::cube("Invalid", 2.0).unwrap();
    for edges in [
        vec![],
        vec![edge(999, 1000)],
        vec![edge(1, 2), edge(1, 2)],
        vec![edge(1, 2), edge(999, 1000)],
    ] {
        let mut mesh = source.clone();
        assert!(mesh
            .bevel_edges_with_options(&edges, 100.0, 4, 0.5, MiterMode::Sharp, true)
            .is_err());
        assert_eq!(mesh, source);
    }
    for (width, segments, profile) in [(f32::NAN, 4, 0.5), (2.0, 17, 0.5), (2.0, 4, 0.0)] {
        let mut mesh = source.clone();
        assert!(mesh
            .bevel_edges_with_options(&corner(), width, segments, profile, MiterMode::Auto, true)
            .is_err());
        assert_eq!(mesh, source);
    }
    let mut cut = source.clone();
    let split = cut.loop_cut(edge(1, 2), 0.5).unwrap();
    let before = cut.clone();
    assert!(cut
        .bevel_edges_with_options(
            &[edge(1, 4), split.selected_edges[0]],
            100.0,
            4,
            0.5,
            MiterMode::Auto,
            true
        )
        .is_err());
    assert_eq!(cut, before);
    let mut exhausted = serde_json::to_value(&source).unwrap();
    exhausted["next_component_id"] = serde_json::json!(u64::MAX);
    let mut mesh: Mesh = serde_json::from_value(exhausted).unwrap();
    let before = mesh.clone();
    let error = mesh
        .bevel_edges_with_options(&corner(), 2.0, 4, 0.5, MiterMode::Auto, true)
        .unwrap_err();
    assert!(
        matches!(error, EzeeError::InvalidMesh(ref message) if message.contains("component ID space exhausted"))
    );
    assert_eq!(mesh, before);
    let mut exhausted = serde_json::to_value(&source).unwrap();
    exhausted["next_component_id"] = serde_json::json!(u64::MAX);
    let mesh: Mesh = serde_json::from_value(exhausted).unwrap();
    let before = mesh.clone();
    let error = mesh
        .bevel_all_edges_with_options(2.0, 1, 0.5, MiterMode::Auto, true)
        .unwrap_err();
    assert!(
        matches!(error, EzeeError::InvalidMesh(ref message) if message.contains("component ID space exhausted"))
    );
    assert_eq!(mesh, before);
}

#[test]
fn options_commands_expose_exact_preview_width_history_save_and_replay() {
    let mut scene = cube();
    let command = Command::BevelOptions {
        object_id: ObjectId(1),
        width: 2.0,
        segments: 1,
        profile: 0.5,
        miter: MiterMode::Sharp,
        clamp_overlap: true,
        profile_curve: None,
    };
    let before = scene.summary().unwrap();
    let dry = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    let (preview, results) = scene
        .preview_commands_with_results(vec![command.clone()])
        .unwrap();
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        serde_json::to_value(&results).unwrap(),
        serde_json::to_value(&dry.results).unwrap()
    );
    let actual = scene.execute(command).unwrap();
    assert_eq!(actual.changed_ids, vec![ObjectId(1)]);
    assert_eq!(
        serde_json::to_value(actual.results).unwrap(),
        serde_json::to_value(results).unwrap()
    );
    assert_eq!(
        scene.object(ObjectId(1)).unwrap(),
        preview.object(ObjectId(1)).unwrap()
    );
    let value = serde_json::to_value(&dry).unwrap();
    assert_eq!(value["results"][0]["result"], "BevelApplied");
    assert_eq!(value["results"][0]["data"]["requested_width"], 2.0);
    assert_eq!(value["results"][0]["data"]["clamped"], true);
    let digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before["digest"]);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), digest);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("options.ezee");
    scene.save(&path).unwrap();
    assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), digest);
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        digest
    );
}

#[test]
fn omitted_option_fields_keep_legacy_ids_changes_and_error_contracts() {
    for (name, old_command, extra) in [
        (
            "mesh.bevel_options",
            Command::Bevel {
                object_id: ObjectId(1),
                width: 0.2,
                segments: 1,
                profile: 0.5,
            },
            serde_json::json!({}),
        ),
        (
            "mesh.bevel_edges_options",
            Command::BevelEdges {
                object_id: ObjectId(1),
                edges: corner(),
                width: 0.2,
                segments: 1,
                profile: 0.5,
            },
            serde_json::json!({"edges": corner()}),
        ),
    ] {
        let mut arguments =
            serde_json::json!({"object_id": 1, "width": 0.2, "segments": 1, "profile": 0.5});
        arguments
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let command: Command =
            serde_json::from_value(serde_json::json!({"command": name, "args": arguments}))
                .unwrap();
        let mut old_scene = cube();
        let mut new_scene = old_scene.clone();
        let old = old_scene.execute(old_command).unwrap();
        let new = new_scene.execute(command).unwrap();
        assert_eq!(
            old_scene.object(ObjectId(1)).unwrap().mesh,
            new_scene.object(ObjectId(1)).unwrap().mesh
        );
        assert_eq!(
            serde_json::to_value(old.results).unwrap()[0]["data"]["change"],
            serde_json::to_value(new.results).unwrap()[0]["data"]["change"]
        );
    }
    let source = Mesh::cube("Errors", 2.0).unwrap();
    let legacy = source.bevel_all_edges(2.0, 4, 0.5).unwrap_err();
    let options = source
        .bevel_all_edges_with_options(2.0, 4, 0.5, MiterMode::Auto, false)
        .unwrap_err();
    assert_eq!(legacy.info().code, options.info().code);
    assert_eq!(legacy.to_string(), options.to_string());
}

#[test]
fn modifier_options_match_destructive_evaluation_and_keep_shape_keys_and_visibility() {
    for miter in [MiterMode::Auto, MiterMode::Patch, MiterMode::Sharp] {
        let mut scene = cube();
        scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: "Retained".into(),
            })
            .unwrap();
        let source = scene.object(ObjectId(1)).unwrap().clone();
        scene
            .execute(Command::AddBevelOptions {
                boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
                object_id: ObjectId(1),
                name: "Options modifier".into(),
                width: 2.0,
                segments: 1,
                profile: 0.5,
                miter,
                clamp_overlap: true,
                profile_curve: None,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        assert_eq!(object.mesh, source.mesh);
        assert_eq!(object.shape_keys, source.shape_keys);
        let expected = source
            .mesh
            .bevel_all_edges_with_options(2.0, 1, 0.5, miter, true)
            .unwrap()
            .0;
        assert_eq!(object.evaluate(EvaluationTarget::Render).unwrap(), expected);
        assert_eq!(
            object.evaluate(EvaluationTarget::Viewport).unwrap(),
            expected
        );
        let mut modifier = object.modifiers[0].clone();
        let Modifier::Bevel(bevel) = &mut modifier else {
            panic!()
        };
        bevel.show_viewport = false;
        scene
            .execute(Command::SetModifier {
                object_id: ObjectId(1),
                modifier,
            })
            .unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        assert_eq!(
            object.evaluate(EvaluationTarget::Viewport).unwrap(),
            source.mesh
        );
        assert_eq!(object.evaluate(EvaluationTarget::Render).unwrap(), expected);
        let before = scene.summary().unwrap();
        assert!(scene
            .execute(Command::BevelEdgesOptions {
                object_id: ObjectId(1),
                edges: corner(),
                width: 0.2,
                segments: 1,
                profile: 0.5,
                miter,
                clamp_overlap: false,
                profile_curve: None,
            })
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
    }
}

#[test]
fn modifier_options_apply_to_a_nonempty_animated_shape_cage_and_apply_prefix_parity() {
    let mut scene = cube();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Lift".into(),
        })
        .unwrap();
    let key = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: key,
            vertices: vec![
                ezee_core::ShapeKeyVertex {
                    vertex_id: Id(5),
                    position: [-1.0, -1.0, 1.6],
                },
                ezee_core::ShapeKeyVertex {
                    vertex_id: Id(6),
                    position: [1.0, -1.0, 1.6],
                },
                ezee_core::ShapeKeyVertex {
                    vertex_id: Id(7),
                    position: [1.0, 1.0, 1.6],
                },
                ezee_core::ShapeKeyVertex {
                    vertex_id: Id(8),
                    position: [-1.0, 1.0, 1.6],
                },
            ],
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: key,
            frame: 0.0,
            weight: 0.0,
            interpolation: ezee_core::Interpolation::Linear,
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: key,
            frame: 20.0,
            weight: 1.0,
            interpolation: ezee_core::Interpolation::Linear,
        })
        .unwrap();
    scene.execute(Command::SetFrame { frame: 10.0 }).unwrap();
    let source = scene.object(ObjectId(1)).unwrap().clone();
    scene
        .execute(Command::AddBevelOptions {
            boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
            object_id: ObjectId(1),
            name: "Animated clamp".into(),
            width: 2.0,
            segments: 1,
            profile: 0.5,
            miter: MiterMode::Sharp,
            clamp_overlap: true,
            profile_curve: None,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.shape_keys, source.shape_keys);
    for frame in [0.0, 10.0, 20.0] {
        let cage = source.evaluate_at(EvaluationTarget::Render, frame).unwrap();
        let expected = cage
            .bevel_all_edges_with_options(2.0, 1, 0.5, MiterMode::Sharp, true)
            .unwrap()
            .0;
        assert_eq!(
            object.evaluate_at(EvaluationTarget::Render, frame).unwrap(),
            expected
        );
        assert_eq!(
            object
                .evaluate_at(EvaluationTarget::Viewport, frame)
                .unwrap(),
            expected
        );
    }
    assert_eq!(object.mesh, source.mesh);
    assert_eq!(object.shape_keys, source.shape_keys);

    let mut all = cube();
    all.execute(Command::AddBevelOptions {
        boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
        object_id: ObjectId(1),
        name: "All".into(),
        width: 2.0,
        segments: 1,
        profile: 0.5,
        miter: MiterMode::Sharp,
        clamp_overlap: true,
        profile_curve: None,
        edge_mask: vec![],
        vertex_mask: vec![],
    })
    .unwrap();
    let object = all.object(ObjectId(1)).unwrap();
    let expected = object.evaluate(EvaluationTarget::Render).unwrap();
    let modifier_id = object.modifiers[0].id();
    all.execute(Command::ApplyModifier {
        object_id: ObjectId(1),
        modifier_id,
        target: EvaluationTarget::Render,
    })
    .unwrap();
    assert_eq!(all.object(ObjectId(1)).unwrap().mesh, expected);
    assert!(all.object(ObjectId(1)).unwrap().modifiers.is_empty());

    let mut masked = cube();
    let edges = vec![edge(1, 2)];
    masked
        .execute(Command::AddBevelOptions {
            boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
            object_id: ObjectId(1),
            name: "Masked".into(),
            width: 2.0,
            segments: 4,
            profile: 0.5,
            miter: MiterMode::Patch,
            clamp_overlap: true,
            profile_curve: None,
            edge_mask: edges.clone(),
            vertex_mask: vec![],
        })
        .unwrap();
    let object = masked.object(ObjectId(1)).unwrap().clone();
    let mut expected = object.mesh.clone();
    expected
        .bevel_edges_with_options(&edges, 2.0, 4, 0.5, MiterMode::Patch, true)
        .unwrap();
    let applied_id = object.modifiers[0].id();
    masked
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id: applied_id,
            target: EvaluationTarget::Viewport,
        })
        .unwrap();
    assert_eq!(masked.object(ObjectId(1)).unwrap().mesh, expected);
}

#[test]
fn option_modifier_render_failure_rolls_back_history_and_allocation_state() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevelOptions {
            boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
            object_id: ObjectId(1),
            name: "Render-only".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            miter: MiterMode::Auto,
            clamp_overlap: false,
            profile_curve: None,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mut modifier = scene.object(ObjectId(1)).unwrap().modifiers[0].clone();
    let Modifier::Bevel(bevel) = &mut modifier else {
        panic!()
    };
    bevel.show_viewport = false;
    scene
        .execute(Command::SetModifier {
            object_id: ObjectId(1),
            modifier,
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let error = scene
        .execute(Command::BevelEdgesOptions {
            object_id: ObjectId(1),
            edges: corner(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            miter: MiterMode::Sharp,
            clamp_overlap: false,
            profile_curve: None,
        })
        .unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene.can_undo());
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .evaluate(EvaluationTarget::Render)
        .is_ok());
}

#[test]
fn vertex_masks_reject_edge_options_and_schema_fifteen_migrates_without_disk_writes() {
    let mut scene = cube();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Legacy".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let mesh = scene.object(ObjectId(1)).unwrap().evaluated_mesh().unwrap();
    let mut old = serde_json::to_value(&scene).unwrap();
    old["schema_version"] = serde_json::json!(15);
    let modifier = old
        .pointer_mut("/contents/objects/1/modifiers/0/data")
        .unwrap()
        .as_object_mut()
        .unwrap();
    modifier.remove("miter");
    modifier.remove("clamp_overlap");
    let bytes = serde_json::to_vec(&old).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("legacy.ezee");
    std::fs::write(&path, &bytes).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(
        migrated
            .object(ObjectId(1))
            .unwrap()
            .evaluated_mesh()
            .unwrap(),
        mesh
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    for (miter, clamp_overlap) in [
        (MiterMode::Sharp, false),
        (MiterMode::Auto, true),
        (MiterMode::Patch, false),
    ] {
        let mut scene = cube();
        let before = scene.summary().unwrap();
        assert!(scene
            .execute(Command::AddBevelOptions {
                boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
                object_id: ObjectId(1),
                name: "Vertex".into(),
                width: 0.2,
                segments: 1,
                profile: 0.5,
                miter,
                clamp_overlap,
                profile_curve: None,
                edge_mask: vec![],
                vertex_mask: vec![Id(1)]
            })
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
    }
}
