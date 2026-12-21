use ezee_core::{
    Command, ComponentId, ComponentTargets, Interpolation, ManagedImage, Material, ObjectId, Scene,
    ShapeKey, ShapeKeyId, ShapeKeyKeyframe, ShapeKeyVertex, TextureColorSpace, TextureRef,
    Transform, TransformKeyframe, TransformSpace,
};
use serde_json::{json, Value};

/// Frozen reference for the pre-cache public digest algorithm. This deliberately
/// materializes `Value` and serializes it so f32 promotion, skipped fields and
/// lexicographic JSON map keys are tested independently of the optimized path.
fn reference_content(scene: &Scene) -> Value {
    let persisted = serde_json::to_value(scene).unwrap();
    let mut content = json!({
        "contents": persisted["contents"],
        "render_settings": persisted["render_settings"],
        "animation_settings": persisted["animation_settings"],
        "current_frame": persisted["current_frame"],
    });
    for object in content["contents"]["objects"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        object.as_object_mut().unwrap().remove("next_modifier_id");
        object["mesh"]
            .as_object_mut()
            .unwrap()
            .remove("next_component_id");
    }
    content
}

fn reference_digest(scene: &Scene) -> String {
    blake3::hash(&serde_json::to_vec(&reference_content(scene)).unwrap())
        .to_hex()
        .to_string()
}

fn assert_parity(scene: &Scene) {
    let expected = reference_digest(scene);
    assert_eq!(scene.digest().unwrap(), expected);
    // Hit the reusable cache too, after reference serialization has exercised
    // every persisted numeric/string/map value without its session state.
    assert_eq!(scene.digest().unwrap(), expected);
}

fn cube() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Digest \"cube\"\n雪".into(),
            size: 2.0,
        })
        .unwrap();
    scene
}

fn component_edit(vertices: Vec<ComponentId>, translation: [f32; 3]) -> Command {
    Command::TransformComponents {
        object_id: ObjectId(1),
        targets: ComponentTargets {
            vertices,
            ..Default::default()
        },
        transform: Transform {
            translation,
            ..Default::default()
        },
        space: TransformSpace::Local,
        pivot: Some([0.0; 3]),
    }
}

fn managed_texture_scene(include_unreferenced_image: bool) -> Scene {
    // Original, deterministic one-pixel RGBA PNGs. Keep payloads in the scene
    // JSON so this exercises the same asset deserialization as a saved project.
    let referenced: ManagedImage = serde_json::from_value(json!({
        "png_base64": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP476DwHwAGAAJfNM1AwAAAAABJRU5ErkJggg=="
    }))
    .unwrap();
    let unreferenced: ManagedImage = serde_json::from_value(json!({
        "png_base64": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNQcPj/HwAEQgJfMvKOtQAAAABJRU5ErkJggg=="
    }))
    .unwrap();
    let mut scene = cube();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Texture paint".into(),
                base_color_texture: Some(TextureRef {
                    path: "paint.png".into(),
                    color_space: TextureColorSpace::Srgb,
                }),
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Texture paint".into(),
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    let mut document = serde_json::to_value(scene).unwrap();
    document["contents"]["materials"]["Texture paint"]["base_color_texture"]["path"] =
        json!(referenced.key());
    let mut images = serde_json::Map::new();
    images.insert(referenced.key(), serde_json::to_value(referenced).unwrap());
    if include_unreferenced_image {
        images.insert(
            unreferenced.key(),
            serde_json::to_value(unreferenced).unwrap(),
        );
    }
    document["contents"]["managed_images"] = Value::Object(images);
    let scene: Scene = serde_json::from_value(document).unwrap();
    scene.validate().unwrap();
    scene
}

#[test]
fn transform_patch_preserves_referenced_texture_assets() {
    let mut scene = managed_texture_scene(false);
    let before = reference_content(&scene);
    let assets_before = scene.load_assets();
    assert_eq!(assets_before.diagnostics[0].status, "ready");
    assert_parity(&scene);
    let result = scene
        .execute(component_edit(vec![ComponentId(1)], [0.0, 0.0, 0.01]))
        .unwrap();
    assert_eq!(result.digest, reference_digest(&scene));
    assert_parity(&scene);
    let after = reference_content(&scene);
    assert_eq!(
        after["contents"]["materials"],
        before["contents"]["materials"]
    );
    assert_eq!(
        after["contents"]["managed_images"],
        before["contents"]["managed_images"]
    );
    assert_eq!(
        scene.load_assets().diagnostics[0].content_digest,
        assets_before.diagnostics[0].content_digest
    );
    assert_eq!(
        after["contents"]["objects"]["1"]["mesh"]["uv0"],
        before["contents"]["objects"]["1"]["mesh"]["uv0"]
    );
}

#[test]
fn transform_digest_falls_back_when_cleanup_prunes_unreferenced_managed_images() {
    let mut scene = managed_texture_scene(true);
    assert_eq!(scene.managed_images().len(), 2);
    let referenced_path = scene.materials()["Texture paint"]
        .base_color_texture
        .as_ref()
        .unwrap()
        .path
        .clone();
    assert_parity(&scene);
    let before = reference_content(&scene);
    let result = scene
        .execute(component_edit(vec![ComponentId(1)], [0.0, 0.0, 0.01]))
        .unwrap();
    assert_eq!(scene.managed_images().len(), 1);
    assert!(scene.managed_images().contains_key(&referenced_path));
    assert_eq!(result.digest, reference_digest(&scene));
    assert_parity(&scene);
    let after = reference_content(&scene);
    assert_eq!(
        after["contents"]["materials"],
        before["contents"]["materials"]
    );
    assert_eq!(scene.load_assets().diagnostics[0].status, "ready");

    scene.undo().unwrap();
    assert_eq!(scene.managed_images().len(), 2);
    assert_eq!(reference_content(&scene), before);
    assert_parity(&scene);
    scene.redo().unwrap();
    assert_eq!(reference_content(&scene), after);
    assert_parity(&scene);
    let replayed = scene.command_log_file().unwrap().replay().unwrap();
    assert_eq!(reference_content(&replayed), after);
    assert_parity(&replayed);
}

#[test]
fn object_transform_patch_matches_reference_with_selection_assets_and_signed_zero() {
    let mut scene = managed_texture_scene(false);
    scene
        .execute(Command::CreateCube {
            name: "Selection source".into(),
            size: 1.0,
        })
        .unwrap();
    scene
        .execute(Command::SelectVertices {
            object_id: ObjectId(2),
            vertex_ids: vec![ComponentId(1), ComponentId(2)],
        })
        .unwrap();
    scene
        .execute(Command::SaveSelectionSet {
            name: "transform targets".into(),
        })
        .unwrap();
    scene
        .execute(Command::SelectObject { id: ObjectId(1) })
        .unwrap();
    let selection_sets = scene.selection_sets().clone();
    let managed_images = scene.managed_images().clone();
    assert_eq!(selection_sets.len(), 1);
    assert_eq!(managed_images.len(), 1);
    assert_parity(&scene);
    let before = reference_content(&scene);
    let transform = Transform {
        translation: [-0.0, -1.25, 0.75],
        rotation_degrees: [0.0, -0.0, 12.5],
        scale: [1.0, 1.0, 1.0],
    };
    let result = scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: transform.clone(),
        })
        .unwrap();
    let after = reference_content(&scene);
    assert_eq!(result.digest, reference_digest(&scene));
    assert_eq!(scene.object(ObjectId(1)).unwrap().transform, transform);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().transform.translation[0].to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .transform
            .rotation_degrees[1]
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(scene.selection_sets(), &selection_sets);
    assert_eq!(scene.managed_images(), &managed_images);
    assert_eq!(
        after["contents"]["selection_sets"],
        before["contents"]["selection_sets"]
    );
    assert_eq!(
        after["contents"]["managed_images"],
        before["contents"]["managed_images"]
    );
    assert_parity(&scene);

    scene.undo().unwrap();
    assert_eq!(reference_content(&scene), before);
    assert_eq!(scene.selection_sets(), &selection_sets);
    assert_eq!(scene.managed_images(), &managed_images);
    assert_parity(&scene);
    scene.redo().unwrap();
    assert_eq!(reference_content(&scene), after);
    assert_parity(&scene);

    let journal = scene.command_log_file().unwrap();
    let replayed = journal.replay().unwrap();
    assert_eq!(reference_content(&replayed), after);
    assert_parity(&replayed);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("object transform digest.ezee");
    scene.save_new(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_eq!(reference_content(&reopened), after);
    assert_eq!(reopened.selection_sets(), &selection_sets);
    assert_eq!(reopened.managed_images(), &managed_images);
    assert_parity(&reopened);
}

#[test]
fn object_transform_digest_falls_back_when_managed_image_cleanup_changes_content() {
    let mut scene = managed_texture_scene(true);
    assert_eq!(scene.managed_images().len(), 2);
    assert_parity(&scene);
    let transform = Transform {
        translation: [f32::from_bits(0x8000_0000), 2.0, -3.0],
        rotation_degrees: [-0.0, 7.0, 0.0],
        scale: [1.0, 1.5, 0.75],
    };
    let result = scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform,
        })
        .unwrap();
    assert_eq!(scene.managed_images().len(), 1);
    assert_eq!(result.digest, reference_digest(&scene));
    assert_parity(&scene);
    scene.undo().unwrap();
    assert_eq!(scene.managed_images().len(), 2);
    assert_parity(&scene);
    scene.redo().unwrap();
    assert_eq!(scene.managed_images().len(), 1);
    assert_parity(&scene);
}

#[test]
fn object_transform_patch_matches_reference_for_valid_finite_transform_values() {
    let mut scene = cube();
    for transform in [
        Transform {
            translation: [-0.0, 0.0, f32::from_bits(1)],
            rotation_degrees: [-0.0, f32::MIN_POSITIVE, -0.0],
            scale: [1.0, 1.0, 1.0],
        },
        Transform {
            translation: [0.1, -123456.79, f32::MIN_POSITIVE],
            rotation_degrees: [12.345679, -360.25, 720.5],
            scale: [0.125, 1.2345679, 8.0],
        },
        Transform {
            translation: [f32::MAX, f32::MIN, -f32::MIN_POSITIVE],
            rotation_degrees: [f32::MAX, f32::MIN, 0.1],
            scale: [0.000002, 1.0, f32::MAX],
        },
    ] {
        assert_parity(&scene);
        let result = scene
            .execute(Command::Transform {
                object_id: ObjectId(1),
                transform,
            })
            .unwrap();
        assert_eq!(result.digest, reference_digest(&scene));
        assert_parity(&scene);
    }
}

#[test]
fn object_transform_digest_falls_back_when_cleanup_retires_stale_selection_sets() {
    let mut document = serde_json::to_value(cube()).unwrap();
    document["contents"]["selection_sets"] = json!({
        "retained": {"object_id": 1, "vertices": [1], "edges": [], "faces": []},
        "stale": {"object_id": 1, "vertices": [u64::MAX], "edges": [], "faces": []}
    });
    let mut scene: Scene = serde_json::from_value(document).unwrap();
    assert!(scene.validate().is_err());
    assert_eq!(scene.selection_sets().len(), 2);
    assert_parity(&scene);
    let result = scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [-0.0, 0.125, -0.25],
                ..Default::default()
            },
        })
        .unwrap();
    assert_eq!(scene.selection_sets().len(), 1);
    assert!(scene.selection_sets().contains_key("retained"));
    assert!(!scene.selection_sets().contains_key("stale"));
    scene.validate().unwrap();
    assert_eq!(result.digest, reference_digest(&scene));
    assert_parity(&scene);
}

#[test]
fn canonical_digest_matches_reference_across_features_ordering_and_finite_numbers() {
    let mut scene = cube();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "z snow 雪".into(),
                base_color: [-0.0, f32::MIN_POSITIVE, 0.12345679, 1.0],
                roughness: 0.9876543,
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "a quote \" \\ \n".into(),
                metallic: f32::from_bits(1),
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "z snow 雪".into(),
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.25,
        })
        .unwrap();
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Soft edges".into(),
            width: 0.125,
            segments: 2,
            profile: 0.4,
            edge_mask: Vec::new(),
            vertex_mask: Vec::new(),
        })
        .unwrap();
    scene
        .execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame: 0.0,
                transform: Transform::default(),
                interpolation: Interpolation::Linear,
            },
        })
        .unwrap();
    assert_parity(&scene);

    // IDs 2 and 10 prove the canonical map order remains lexical, while
    // reversed vertex/face storage retains persisted order rather than IDs.
    let mut document = serde_json::to_value(&scene).unwrap();
    let template = document["contents"]["objects"]["1"].clone();
    for id in [10_u64, 2] {
        let mut object = template.clone();
        object["id"] = json!(id);
        object["name"] = json!(format!("Object {id}"));
        document["contents"]["objects"][id.to_string()] = object;
    }
    document["next_object_id"] = json!(11);
    document["contents"]["objects"]["1"]["mesh"]["vertices"]
        .as_array_mut()
        .unwrap()
        .reverse();
    document["contents"]["objects"]["1"]["mesh"]["faces"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let reordered: Scene = serde_json::from_value(document).unwrap();
    reordered.validate().unwrap();
    assert_parity(&reordered);

    // Digest accepts any finite f32 bit pattern serialized by the old JSON
    // algorithm, independently of render validation's color ranges.
    let mut numbers = cube();
    for value in [
        0.0,
        -0.0,
        f32::from_bits(1),
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        0.1,
        -123456.79,
    ] {
        numbers.render_settings.environment[0] = value;
        assert_parity(&numbers);
    }
}

#[test]
fn transform_patch_matches_reference_with_shape_keys_normals_and_session_lifecycle() {
    let mut scene = cube();
    let mut document = serde_json::to_value(&scene).unwrap();
    let faces = document["contents"]["objects"]["1"]["mesh"]["faces"]
        .as_array()
        .unwrap()
        .clone();
    for face in faces {
        let id = face["id"].as_u64().unwrap().to_string();
        document["contents"]["objects"]["1"]["mesh"]["corner_normals"][id] =
            json!(vec![[0.0, 0.0, 1.0]; 4]);
    }
    scene = serde_json::from_value(document).unwrap();
    scene.validate().unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Sparse target".into(),
        })
        .unwrap();
    scene
        .execute(Command::SetShapeKey {
            object_id: ObjectId(1),
            shape_key: ShapeKey {
                id: ShapeKeyId(1),
                blend_mode: Default::default(),
                default_weight: 0.0,
                name: "Sparse target".into(),
                vertices: vec![ShapeKeyVertex {
                    vertex_id: ComponentId(1),
                    position: [-1.0, -1.0, -0.9],
                }],
                keyframes: vec![ShapeKeyKeyframe {
                    frame: 0.0,
                    weight: 0.25,
                    interpolation: Interpolation::Step,
                }],
            },
        })
        .unwrap();
    let original = serde_json::to_value(&scene).unwrap();
    assert_parity(&scene);
    let result = scene
        .execute(component_edit(
            vec![ComponentId(1), ComponentId(2)],
            [0.0, 0.0, 0.01],
        ))
        .unwrap();
    assert_eq!(result.digest, reference_digest(&scene));
    assert_parity(&scene);
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .corner_normals
        .is_empty());
    scene.undo().unwrap();
    assert_parity(&scene);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().mesh.corner_normals.len(),
        6
    );
    scene.redo().unwrap();
    assert_parity(&scene);
    let journal = scene.command_log_file().unwrap();
    let replayed = journal.replay().unwrap();
    assert_parity(&replayed);
    assert_eq!(scene.digest().unwrap(), replayed.digest().unwrap());

    let before_failed = serde_json::to_value(&scene).unwrap();
    let before_digest = scene.digest().unwrap();
    assert!(scene
        .execute(component_edit(vec![ComponentId(u64::MAX)], [0.0; 3]))
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before_failed);
    assert_eq!(scene.digest().unwrap(), before_digest);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("digest contract.ezee");
    scene.save_new(&path).unwrap();
    let reopened = Scene::open(path).unwrap();
    assert_parity(&reopened);
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert_ne!(serde_json::to_value(&scene).unwrap(), original);
}

#[test]
fn streamed_save_preserves_canonical_pretty_json_bytes() {
    let scene = cube();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("streamed-save.ezee");
    scene.save_new(&path).unwrap();

    let expected = serde_json::to_vec_pretty(&scene).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), expected);
}

#[test]
fn warmed_digest_cache_is_isolated_across_cloned_scene_branches() {
    let mut left = cube();
    assert_parity(&left);
    let frozen = left.clone();
    let frozen_content = reference_content(&frozen);
    let frozen_digest = frozen.digest().unwrap();
    let mut right = left.clone();

    // Both branches initially share a warm digest tree. Editing one branch
    // must leave every other branch's cached and independently rebuilt digest
    // consistent with its own document, including subsequent branch edits.
    left.execute(component_edit(vec![ComponentId(1)], [0.0, 0.0, 0.01]))
        .unwrap();
    right
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [-12345.678, 0.0000001, -0.0],
                ..Default::default()
            },
        })
        .unwrap();
    for scene in [&left, &right, &frozen] {
        assert_parity(scene);
    }
    assert_eq!(reference_content(&frozen), frozen_content);
    assert_eq!(frozen.digest().unwrap(), frozen_digest);
    assert_ne!(left.digest().unwrap(), right.digest().unwrap());

    // Repeated successful edits exercise uniquely owned caches as well as
    // shared ones; undo/redo and journal replay must retain canonical parity.
    for amount in [0.001, -0.002, 0.00001] {
        left.execute(component_edit(vec![ComponentId(1)], [0.0, 0.0, amount]))
            .unwrap();
        assert_parity(&left);
        assert_parity(&right);
        assert_parity(&frozen);
    }
    left.undo().unwrap();
    assert_parity(&left);
    left.redo().unwrap();
    assert_parity(&left);
    let replayed = left.command_log_file().unwrap().replay().unwrap();
    assert_parity(&replayed);
    assert_eq!(left.digest().unwrap(), replayed.digest().unwrap());
    assert_eq!(frozen.digest().unwrap(), frozen_digest);
    assert_eq!(reference_content(&frozen), frozen_content);
}

#[test]
fn candidate_component_edits_preserve_rollback_after_geometry_validation_failure() {
    let mut scene = cube();
    assert_parity(&scene);
    let frozen = scene.clone();
    let original_document = serde_json::to_value(&scene).unwrap();
    let original_log = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let original_digest = scene.digest().unwrap();
    let collapse = Command::TransformComponents {
        object_id: ObjectId(1),
        targets: ComponentTargets {
            vertices: vec![
                ComponentId(5),
                ComponentId(6),
                ComponentId(7),
                ComponentId(8),
            ],
            ..Default::default()
        },
        // The large finite transform produces non-finite coordinates during
        // the in-place edit; final mesh validation must reject it after mutation.
        transform: Transform {
            translation: [f32::MAX; 3],
            scale: [f32::MAX; 3],
            ..Default::default()
        },
        space: TransformSpace::Local,
        pivot: Some([0.0; 3]),
    };

    // This failure occurs after coordinates have been written and the final
    // full mesh validation rejects the non-finite geometry.
    // Public Object callers retain their atomic wrapper; Scene callers discard
    // their private candidate, including prior commands in a failed batch.
    let mut public_object = scene.object(ObjectId(1)).unwrap().clone();
    let original_object = serde_json::to_value(&public_object).unwrap();
    let Command::TransformComponents {
        targets,
        transform,
        space,
        pivot,
        ..
    } = collapse.clone()
    else {
        unreachable!()
    };
    assert!(public_object
        .transform_components(&targets, &transform, space, pivot, scene.current_frame)
        .is_err());
    assert_eq!(
        serde_json::to_value(public_object).unwrap(),
        original_object
    );
    for (commands, dry_run) in [
        (vec![collapse.clone()], false),
        (vec![collapse.clone()], true),
        (
            vec![
                Command::Transform {
                    object_id: ObjectId(1),
                    transform: Transform {
                        translation: [1.0, 2.0, 3.0],
                        ..Default::default()
                    },
                },
                collapse.clone(),
            ],
            false,
        ),
    ] {
        assert!(scene
            .execute_batch(scene.project_id, scene.revision, commands, dry_run)
            .is_err());
        assert_eq!(serde_json::to_value(&scene).unwrap(), original_document);
        assert_eq!(scene.digest().unwrap(), original_digest);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            original_log
        );
        assert_parity(&scene);
        assert_parity(&frozen);
    }
    assert!(scene.preview_commands(vec![collapse]).is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), original_document);
    assert_eq!(frozen.digest().unwrap(), original_digest);
}

fn assert_state_parity(scene: &Scene) {
    // Keep the original typed (declaration-order, f32) state hash independent
    // of the content digest's sorted Value/f64 representation.
    let expected = blake3::hash(&serde_json::to_vec(scene).unwrap())
        .to_hex()
        .to_string();
    assert_eq!(scene.command_log_file().unwrap().final_state, expected);
    assert_eq!(scene.command_log_file().unwrap().final_state, expected);
}

#[test]
fn state_digest_cache_tracks_public_metadata_including_signed_zero() {
    let mut scene = cube();
    assert_state_parity(&scene);
    for value in [0.0, -0.0, f32::from_bits(1), 0.125] {
        scene.current_frame = value;
        scene.render_settings.environment[0] = value;
        scene.animation_settings.frame_start = value;
        assert_state_parity(&scene);
    }
    scene.revision += 4;
    assert_state_parity(&scene);
    scene.project_id = uuid::Uuid::new_v4();
    assert_state_parity(&scene);
    scene.schema_version -= 1;
    assert_state_parity(&scene);

    // Revision is publicly mutable. A history transition must invalidate the
    // cached state even if the caller arranges for the next revision to equal
    // the previous cache key while history restores different private contents.
    let mut collision = cube();
    assert_state_parity(&collision);
    collision.revision = 0;
    collision.undo().unwrap();
    assert!(collision.objects().is_empty());
    assert_state_parity(&collision);
    assert_parity(&collision);
}

#[test]
fn state_digest_cache_retains_exact_journal_history_replay_and_clone_isolation() {
    let mut scene = cube();
    assert_state_parity(&scene);
    let frozen = scene.clone();
    let original = scene.command_log_file().unwrap().final_state;
    for distance in [0.01, -0.02, 0.03] {
        let expected_before = blake3::hash(&serde_json::to_vec(&scene).unwrap())
            .to_hex()
            .to_string();
        scene
            .execute(component_edit(vec![ComponentId(1)], [0.0, 0.0, distance]))
            .unwrap();
        assert_state_parity(&scene);
        assert_eq!(
            scene
                .command_log_file()
                .unwrap()
                .entries
                .last()
                .unwrap()
                .state_before,
            expected_before
        );
        assert_state_parity(&frozen);
    }
    scene.undo().unwrap();
    assert_state_parity(&scene);
    scene.redo().unwrap();
    assert_state_parity(&scene);
    scene
        .execute(Command::Duplicate {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene.undo().unwrap();
    assert_state_parity(&scene);
    let before_failure = scene.command_log_file().unwrap().final_state;
    assert!(scene
        .execute(component_edit(vec![ComponentId(u64::MAX)], [0.0; 3]))
        .is_err());
    assert_state_parity(&scene);
    assert_eq!(
        scene.command_log_file().unwrap().final_state,
        before_failure
    );
    let replayed = scene.command_log_file().unwrap().replay().unwrap();
    assert_state_parity(&replayed);
    assert_eq!(
        serde_json::to_vec(&replayed).unwrap(),
        serde_json::to_vec(&scene).unwrap()
    );
    assert_eq!(frozen.command_log_file().unwrap().final_state, original);
}
