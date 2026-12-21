use ezee_core::{
    Command, ComponentId as Id, EdgeRef, EvaluationTarget, EzeeError, Mesh, MiterMode, Modifier,
    ObjectId, Scene,
};

fn edge(a: u64, b: u64) -> EdgeRef {
    EdgeRef::new(Id(a), Id(b)).unwrap()
}

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Profile curve".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn asymmetric() -> Vec<[f32; 2]> {
    vec![
        [1.0, 0.0],
        [0.50, 0.08],
        [0.18, 0.33],
        [0.04, 0.66],
        [0.0, 1.0],
    ]
}

fn position_set(mesh: &Mesh) -> Vec<[i32; 3]> {
    let mut positions: Vec<_> = mesh
        .vertices
        .iter()
        .map(|vertex| {
            vertex
                .position
                .map(|value| (value * 100_000.0).round() as i32)
        })
        .collect();
    positions.sort();
    positions
}

#[test]
fn custom_curve_changes_the_cross_section_and_is_order_independent() {
    let curve = asymmetric();
    let source = cube().object(ObjectId(1)).unwrap().mesh.clone();
    let mut first = source.clone();
    let first_change = first
        .bevel_edges_with_profile_curve(
            &[edge(1, 2)],
            0.2,
            4,
            0.5,
            MiterMode::Auto,
            false,
            Some(&curve),
        )
        .unwrap()
        .0;
    let mut reversed = source.clone();
    let reversed_change = reversed
        .bevel_edges_with_profile_curve(
            &[EdgeRef {
                from: Id(2),
                to: Id(1),
            }],
            0.2,
            4,
            0.5,
            MiterMode::Auto,
            false,
            Some(&curve),
        )
        .unwrap()
        .0;
    assert_eq!(first, reversed);
    assert_eq!(
        serde_json::to_value(&first_change).unwrap(),
        serde_json::to_value(&reversed_change).unwrap()
    );
    assert_eq!(first.validate().unwrap().boundary_edges, 0);
    // The canonical 1->2 half-edge belongs to the y=-1 face: x is
    // its inward +Z setback and y is the opposite face's inward +Y.
    for [x, y] in &curve {
        for end in [-1.0f32, 1.0] {
            assert!(
                first.vertices.iter().any(|vertex| {
                    let p = vertex.position;
                    (p[0] - end).abs() < 1e-5
                        && (p[1] - (-1.0 + 0.2 * y)).abs() < 1e-5
                        && (p[2] - (-1.0 + 0.2 * x)).abs() < 1e-5
                }),
                "missing profile sample {:?}",
                [x, y]
            );
        }
    }

    let mut scalar = source.clone();
    scalar.bevel_edges(&[edge(1, 2)], 0.2, 4, 0.5).unwrap();
    assert_ne!(first, scalar);

    let mut reordered = source.clone();
    reordered.faces.reverse();
    reordered
        .bevel_edges_with_profile_curve(
            &[edge(1, 2)],
            0.2,
            4,
            0.5,
            MiterMode::Auto,
            false,
            Some(&curve),
        )
        .unwrap();
    assert_eq!(position_set(&first), position_set(&reordered));
}

#[test]
fn two_sample_curve_is_the_flat_legacy_profile_and_defaults_are_identical() {
    let curve = vec![[1.0, 0.0], [0.0, 1.0]];
    let source = cube().object(ObjectId(1)).unwrap().mesh.clone();
    let expected = source.bevel_all_edges(0.2, 1, 0.5).unwrap();
    let (actual, width) = source
        .bevel_all_edges_with_profile_curve(0.2, 1, 0.95, MiterMode::Auto, false, Some(&curve))
        .unwrap();
    assert_eq!(width, 0.2);
    assert_eq!(actual, expected);

    let mut omitted = source.clone();
    let mut explicit = source.clone();
    let omitted_change =
        omitted.bevel_edges_with_options(&[edge(1, 2)], 0.2, 1, 0.5, MiterMode::Auto, false);
    let explicit_change = explicit.bevel_edges_with_profile_curve(
        &[edge(1, 2)],
        0.2,
        1,
        0.95,
        MiterMode::Auto,
        false,
        Some(&curve),
    );
    assert_eq!(
        serde_json::to_value(omitted_change.unwrap()).unwrap(),
        serde_json::to_value(explicit_change.unwrap()).unwrap()
    );
    assert_eq!(omitted, explicit);
}

#[test]
fn curve_validation_is_strict_and_atomic() {
    let source = cube().object(ObjectId(1)).unwrap().mesh.clone();
    let invalid = [
        vec![],
        vec![[1.0, 0.0]],
        vec![[0.0, 0.0], [0.0, 1.0]],
        vec![[1.0, 0.0], [0.0, 1.0], [0.0, 1.0]],
        vec![[1.0, 0.0], [0.6, 0.1], [0.3, 0.9], [0.0, 1.0]],
        vec![[1.0, 0.0], [0.5, 0.5], [0.0, 1.0]],
        vec![[1.0, 0.0], [0.5, 0.499_999_9], [0.0, 1.0]],
        vec![[1.0, 0.0], [1.1, 0.3], [0.0, 1.0]],
        vec![[1.0, 0.0], [0.4, f32::NAN], [0.0, 1.0]],
        vec![[1.0, 0.0]; 18],
    ];
    for curve in invalid {
        let mut mesh = source.clone();
        let before = mesh.clone();
        let error = mesh
            .bevel_edges_with_profile_curve(
                &[edge(1, 2)],
                0.2,
                curve.len().saturating_sub(1).max(1) as u32,
                0.5,
                MiterMode::Auto,
                true,
                Some(&curve),
            )
            .unwrap_err();
        assert!(matches!(error, EzeeError::InvalidArgument(_)));
        assert_eq!(mesh, before);
    }
    let mut mesh = source.clone();
    let curve = asymmetric();
    let error = mesh
        .bevel_edges_with_profile_curve(
            &[edge(1, 2)],
            0.2,
            3,
            0.5,
            MiterMode::Auto,
            false,
            Some(&curve),
        )
        .unwrap_err();
    assert!(error.to_string().contains("sample count"));
    assert_eq!(mesh, source);

    let curve: Vec<_> = (0..=16)
        .map(|step| {
            let t = step as f32 / 16.0;
            let u = 1.0 - t;
            let denominator = u * u + 2.0_f32.sqrt() * u * t + t * t;
            [u * u / denominator, t * t / denominator]
        })
        .collect();
    mesh.bevel_edges_with_profile_curve(
        &[edge(1, 2)],
        0.2,
        16,
        0.5,
        MiterMode::Auto,
        false,
        Some(&curve),
    )
    .unwrap();
    assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
}

#[test]
fn curves_keep_corner_miters_uv_materials_and_all_edge_face_order() {
    let curve = asymmetric();
    let mut source = cube().object(ObjectId(1)).unwrap().mesh.clone();
    source.project_uv0_box(1.0).unwrap();
    for (slot, face) in source.faces.iter_mut().enumerate() {
        face.material_slot = Some(slot as u32);
    }
    for edges in [
        vec![edge(1, 2)],
        vec![edge(1, 2), edge(2, 3)],
        vec![edge(2, 6), edge(5, 6), edge(6, 7)],
        vec![edge(1, 2), edge(7, 8)],
    ] {
        for miter in [MiterMode::Auto, MiterMode::Patch, MiterMode::Sharp] {
            let mut mesh = source.clone();
            let (change, width) = mesh
                .bevel_edges_with_profile_curve(&edges, 0.2, 4, 0.5, miter, false, Some(&curve))
                .unwrap();
            assert_eq!(width, 0.2);
            assert_eq!(mesh.validate().unwrap().boundary_edges, 0);
            assert_eq!(mesh.uv0.len(), mesh.faces.len());
            for (old, children) in &change.face_remap {
                for child in children {
                    assert_eq!(
                        source.face(*old).unwrap().material_slot,
                        mesh.face(*child).unwrap().material_slot
                    );
                }
            }
            let reversed: Vec<_> = edges
                .iter()
                .rev()
                .map(|edge| EdgeRef {
                    from: edge.to,
                    to: edge.from,
                })
                .collect();
            let mut other = source.clone();
            other
                .bevel_edges_with_profile_curve(&reversed, 0.2, 4, 0.5, miter, false, Some(&curve))
                .unwrap();
            assert_eq!(mesh, other);
        }
    }
    let all_edges: Vec<_> = source
        .edges()
        .unwrap()
        .iter()
        .map(|entry| entry.edge)
        .collect();
    for miter in [MiterMode::Auto, MiterMode::Patch, MiterMode::Sharp] {
        let (all, _) = source
            .bevel_all_edges_with_profile_curve(0.2, 4, 0.5, miter, false, Some(&curve))
            .unwrap();
        let mut selected = source.clone();
        selected
            .bevel_edges_with_profile_curve(&all_edges, 0.2, 4, 0.5, miter, false, Some(&curve))
            .unwrap();
        assert_eq!(position_set(&all), position_set(&selected));
        assert_eq!(all.uv0, selected.uv0);
        for (original, inset) in source.faces.iter().zip(&all.faces) {
            assert_eq!(original.material_slot, inset.material_slot);
            assert!(
                (source.normal(original).unwrap() - all.normal(inset).unwrap()).length() < 1e-5
            );
        }
    }
}

#[test]
fn curve_clamp_reports_width_and_preserves_preview_history_save_and_replay() {
    for selected in [false, true] {
        let mut scene = cube();
        let curve = asymmetric();
        let command = if selected {
            Command::BevelEdgesOptions {
                object_id: ObjectId(1),
                edges: vec![edge(1, 2)],
                width: 2.0,
                segments: 4,
                profile: 0.5,
                miter: MiterMode::Sharp,
                clamp_overlap: true,
                profile_curve: Some(curve),
            }
        } else {
            Command::BevelOptions {
                object_id: ObjectId(1),
                width: 2.0,
                segments: 4,
                profile: 0.5,
                miter: MiterMode::Sharp,
                clamp_overlap: true,
                profile_curve: Some(curve),
            }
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
        assert_eq!(scene.summary().unwrap(), before);
        let (preview, preview_results) = scene
            .preview_commands_with_results(vec![command.clone()])
            .unwrap();
        let actual = scene.execute(command).unwrap();
        assert_eq!(
            serde_json::to_value(&dry.results).unwrap(),
            serde_json::to_value(&actual.results).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&preview_results).unwrap(),
            serde_json::to_value(&actual.results).unwrap()
        );
        let result = serde_json::to_value(&actual.results).unwrap();
        assert_eq!(result[0]["data"]["requested_width"], 2.0);
        assert_eq!(result[0]["data"]["clamped"], true);
        assert!(result[0]["data"]["effective_width"].as_f64().unwrap() > 0.1);
        assert!(result[0]["data"]["effective_width"].as_f64().unwrap() < 2.0);
        assert_eq!(
            scene.object(ObjectId(1)).unwrap(),
            preview.object(ObjectId(1)).unwrap()
        );
        let digest = scene.digest().unwrap();
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), digest);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("curve.ezee");
        scene.save(&path).unwrap();
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), digest);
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
}

#[test]
fn curve_modifier_samples_nonempty_animated_shape_cages_and_applies_both_masks() {
    let curve = asymmetric();
    for selected in [false, true] {
        let edges = if selected { vec![edge(1, 2)] } else { vec![] };
        let mut scene = cube();
        scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: "Lift top".into(),
            })
            .unwrap();
        let shape_key_id = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
        scene
            .execute(Command::SetShapeKeyVertices {
                object_id: ObjectId(1),
                shape_key_id,
                vertices: [
                    (5, [-1.0, -1.0, 1.6]),
                    (6, [1.0, -1.0, 1.6]),
                    (7, [1.0, 1.0, 1.6]),
                    (8, [-1.0, 1.0, 1.6]),
                ]
                .into_iter()
                .map(|(id, position)| ezee_core::ShapeKeyVertex {
                    vertex_id: Id(id),
                    position,
                })
                .collect(),
            })
            .unwrap();
        for (frame, weight) in [(0.0, 0.0), (20.0, 1.0)] {
            scene
                .execute(Command::SetShapeKeyKeyframe {
                    object_id: ObjectId(1),
                    shape_key_id,
                    frame,
                    weight,
                    interpolation: ezee_core::Interpolation::Linear,
                })
                .unwrap();
        }
        scene.execute(Command::SetFrame { frame: 10.0 }).unwrap();
        let source = scene.object(ObjectId(1)).unwrap().clone();
        scene
            .execute(Command::AddBevelOptions {
                boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
                object_id: ObjectId(1),
                name: "Animated custom curve".into(),
                width: 2.0,
                segments: 4,
                profile: 0.5,
                miter: MiterMode::Sharp,
                clamp_overlap: true,
                profile_curve: Some(curve.clone()),
                edge_mask: edges.clone(),
                vertex_mask: vec![],
            })
            .unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        assert_eq!(object.mesh, source.mesh);
        assert_eq!(object.shape_keys, source.shape_keys);
        for frame in [0.0, 10.0, 20.0] {
            let mut expected = source.evaluate_at(EvaluationTarget::Render, frame).unwrap();
            if selected {
                expected
                    .bevel_edges_with_profile_curve(
                        &edges,
                        2.0,
                        4,
                        0.5,
                        MiterMode::Sharp,
                        true,
                        Some(&curve),
                    )
                    .unwrap();
            } else {
                expected = expected
                    .bevel_all_edges_with_profile_curve(
                        2.0,
                        4,
                        0.5,
                        MiterMode::Sharp,
                        true,
                        Some(&curve),
                    )
                    .unwrap()
                    .0;
            }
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

        let mut apply = cube();
        let mut expected = apply.object(ObjectId(1)).unwrap().mesh.clone();
        if selected {
            expected
                .bevel_edges_with_profile_curve(
                    &edges,
                    0.2,
                    4,
                    0.5,
                    MiterMode::Patch,
                    false,
                    Some(&curve),
                )
                .unwrap();
        } else {
            expected = expected
                .bevel_all_edges_with_profile_curve(
                    0.2,
                    4,
                    0.5,
                    MiterMode::Patch,
                    false,
                    Some(&curve),
                )
                .unwrap()
                .0;
        }
        apply
            .execute(Command::AddWeightedNormal {
                object_id: ObjectId(1),
                name: "Prefix normals".into(),
                strength: 1.0,
            })
            .unwrap();
        apply
            .execute(Command::AddBevelOptions {
                boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
                object_id: ObjectId(1),
                name: "Prefix curve".into(),
                width: 0.2,
                segments: 4,
                profile: 0.5,
                miter: MiterMode::Patch,
                clamp_overlap: false,
                profile_curve: Some(curve.clone()),
                edge_mask: edges,
                vertex_mask: vec![],
            })
            .unwrap();
        let curve_id = apply.object(ObjectId(1)).unwrap().modifiers[1].id();
        apply
            .execute(Command::AddWeightedNormal {
                object_id: ObjectId(1),
                name: "Suffix normals".into(),
                strength: 0.5,
            })
            .unwrap();
        let fully_evaluated = apply
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap();
        apply
            .execute(Command::ApplyModifier {
                object_id: ObjectId(1),
                modifier_id: curve_id,
                target: EvaluationTarget::Render,
            })
            .unwrap();
        let object = apply.object(ObjectId(1)).unwrap();
        assert_eq!(object.mesh, expected);
        assert_eq!(object.modifiers.len(), 1);
        assert_eq!(
            object.evaluate(EvaluationTarget::Render).unwrap(),
            fully_evaluated
        );
    }
}

#[test]
fn curve_failures_keep_targets_allocators_modifiers_and_history_unchanged() {
    let curve = asymmetric();
    let source = cube().object(ObjectId(1)).unwrap().mesh.clone();
    for edges in [vec![edge(999, 1000)], vec![], vec![edge(1, 2), edge(1, 2)]] {
        let mut mesh = source.clone();
        assert!(mesh
            .bevel_edges_with_profile_curve(
                &edges,
                2.0,
                4,
                0.5,
                MiterMode::Sharp,
                true,
                Some(&curve)
            )
            .is_err());
        assert_eq!(mesh, source);
    }
    let mut open = source.clone();
    open.faces.pop();
    let before = open.clone();
    assert!(open
        .bevel_edges_with_profile_curve(
            &[edge(1, 2)],
            2.0,
            4,
            0.5,
            MiterMode::Sharp,
            true,
            Some(&curve)
        )
        .is_err());
    assert_eq!(open, before);
    let mut value = serde_json::to_value(&source).unwrap();
    value["next_component_id"] = serde_json::json!(u64::MAX);
    let exhausted: Mesh = serde_json::from_value(value).unwrap();
    for selected in [false, true] {
        let mut mesh = exhausted.clone();
        let error = if selected {
            mesh.bevel_edges_with_profile_curve(
                &[edge(1, 2)],
                2.0,
                4,
                0.5,
                MiterMode::Sharp,
                true,
                Some(&curve),
            )
            .unwrap_err()
        } else {
            mesh.bevel_all_edges_with_profile_curve(
                2.0,
                4,
                0.5,
                MiterMode::Sharp,
                true,
                Some(&curve),
            )
            .unwrap_err()
        };
        assert!(matches!(error, EzeeError::InvalidMesh(ref message)
                        if message.contains("component ID space exhausted")));
        assert_eq!(mesh, exhausted);
    }
    let mut scene = cube();
    let before = serde_json::to_value(&scene).unwrap();
    assert!(scene
        .execute(Command::AddBevelOptions {
            boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
            object_id: ObjectId(1),
            name: "Unsupported vertex curve".into(),
            width: 0.2,
            segments: 1,
            profile: 0.5,
            miter: MiterMode::Auto,
            clamp_overlap: false,
            profile_curve: Some(vec![[1.0, 0.0], [0.0, 1.0]]),
            edge_mask: vec![],
            vertex_mask: vec![Id(1)],
        })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);

    scene
        .execute(Command::AddBevelOptions {
            boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
            object_id: ObjectId(1),
            name: "Render-only curve".into(),
            width: 0.2,
            segments: 4,
            profile: 0.5,
            miter: MiterMode::Sharp,
            clamp_overlap: false,
            profile_curve: Some(curve.clone()),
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
            edges: vec![edge(1, 2)],
            width: 0.2,
            segments: 4,
            profile: 0.5,
            miter: MiterMode::Sharp,
            clamp_overlap: false,
            profile_curve: Some(curve),
        })
        .unwrap_err();
    assert_eq!(error.info().code, "modifier_evaluation_failed");
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
}

#[test]
fn curve_modifier_evaluates_applies_and_migrates_schema_sixteen() {
    let curve = asymmetric();
    let mut scene = cube();
    scene
        .execute(Command::AddBevelOptions {
            boundary_mode: ezee_core::BevelBoundaryMode::ClosedOnly,
            object_id: ObjectId(1),
            name: "Curved modifier".into(),
            width: 0.2,
            segments: 4,
            profile: 0.5,
            miter: MiterMode::Patch,
            clamp_overlap: false,
            profile_curve: Some(curve.clone()),
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap().clone();
    let evaluated = object
        .evaluate(ezee_core::EvaluationTarget::Render)
        .unwrap();
    let modifier_id = object.modifiers[0].id();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("curve-modifier.ezee");
    scene.save(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.object(ObjectId(1)).unwrap(), &object);
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .digest()
            .unwrap(),
        scene.digest().unwrap()
    );
    let Modifier::Bevel(saved_modifier) = &reopened.object(ObjectId(1)).unwrap().modifiers[0]
    else {
        panic!("expected bevel")
    };
    assert_eq!(saved_modifier.profile_curve.as_ref(), Some(&curve));
    scene
        .execute(Command::ApplyModifier {
            object_id: ObjectId(1),
            modifier_id,
            target: ezee_core::EvaluationTarget::Render,
        })
        .unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, evaluated);
    assert!(scene.object(ObjectId(1)).unwrap().modifiers.is_empty());

    let mut with_modifier = cube();
    with_modifier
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
    let mut old = serde_json::to_value(&with_modifier).unwrap();
    old["schema_version"] = serde_json::json!(16);
    old.pointer_mut("/contents/objects/1/modifiers/0/data")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("profile_curve");
    let before = serde_json::to_vec(&old).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("schema16.ezee");
    std::fs::write(&path, &before).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(std::fs::read(path).unwrap(), before);
    assert_eq!(
        migrated
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap(),
        with_modifier
            .object(ObjectId(1))
            .unwrap()
            .evaluate(EvaluationTarget::Render)
            .unwrap()
    );
    let Modifier::Bevel(modifier) = &migrated.object(ObjectId(1)).unwrap().modifiers[0] else {
        panic!("expected bevel")
    };
    assert_eq!(modifier.profile_curve, None);
}
