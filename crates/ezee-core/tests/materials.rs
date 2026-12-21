use ezee_core::{
    linear_to_srgb, srgb_to_linear, Command, EzeeError, Material, ObjectId, Scene,
    TextureColorSpace, TextureRef,
};

fn scene_with_two_users() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "A".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::Duplicate {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Paint".into(),
                base_color: [0.1, 0.2, 0.3, 1.0],
                metallic: 0.4,
                roughness: 0.25,
                emission_color: [0.01, 0.02, 0.03],
                emission_strength: 2.0,
                ambient_occlusion: 0.7,
                base_color_texture: None,
                normal_texture: None,
                height_texture: None,
                normal_scale: 1.0,
                height_scale: 0.05,
                blend_mode: Default::default(),
                transmission: 0.0,
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Paint".into(),
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(2),
            material: "Paint".into(),
        })
        .unwrap();
    scene
}

#[test]
fn material_set_updates_all_users_and_supports_rename() {
    let mut scene = scene_with_two_users();
    let geometry_key = scene
        .object(ObjectId(1))
        .unwrap()
        .evaluation_key(ezee_core::EvaluationTarget::Viewport)
        .unwrap();
    let mut material = scene.materials().get("Paint").unwrap().clone();
    material.name = "Paint Updated".into();
    material.roughness = 0.8;
    material.emission_strength = 4.0;
    let command = Command::SetMaterial {
        name: "Paint".into(),
        material,
    };
    let before = scene.summary().unwrap();
    let preview = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![command.clone()],
            true,
        )
        .unwrap();
    assert!(preview.dry_run);
    assert_eq!(scene.summary().unwrap(), before);
    let result = scene.execute(command).unwrap();
    assert_eq!(
        scene
            .object(ObjectId(1))
            .unwrap()
            .evaluation_key(ezee_core::EvaluationTarget::Viewport)
            .unwrap(),
        geometry_key
    );
    assert!(matches!(
        result.results[0],
        ezee_core::CommandResult::MaterialChanged { .. }
    ));
    assert!(!scene.materials().contains_key("Paint"));
    assert_eq!(scene.materials()["Paint Updated"].roughness, 0.8);
    assert_eq!(
        scene.object(ObjectId(1)).unwrap().material.as_deref(),
        Some("Paint Updated")
    );
    assert_eq!(
        scene.object(ObjectId(2)).unwrap().material.as_deref(),
        Some("Paint Updated")
    );
    let rpc = ezee_core::protocol::handle_line(
        &mut scene,
        &serde_json::json!({
            "jsonrpc":"2.0", "id":1, "method":"scene.material", "params":{"name":"Paint Updated"}
        })
        .to_string(),
    );
    assert!(rpc.error.is_none());
    assert_eq!(rpc.result.unwrap()["object_ids"], serde_json::json!([1, 2]));
}

#[test]
fn material_removal_requires_explicit_unassignment_and_is_undoable() {
    let mut scene = scene_with_two_users();
    let before = scene.digest().unwrap();
    assert!(matches!(
        scene.execute(Command::RemoveMaterial {
            name: "Paint".into(),
            unassign: false
        }),
        Err(EzeeError::InvalidArgument(_))
    ));
    assert_eq!(scene.digest().unwrap(), before);
    scene
        .execute(Command::RemoveMaterial {
            name: "Paint".into(),
            unassign: true,
        })
        .unwrap();
    assert!(scene.materials().is_empty());
    assert!(scene.object(ObjectId(1)).unwrap().material.is_none());
    scene.undo().unwrap();
    assert!(scene.materials().contains_key("Paint"));
    assert_eq!(
        scene.object(ObjectId(2)).unwrap().material.as_deref(),
        Some("Paint")
    );
    scene
        .execute(Command::UnassignMaterial {
            object_id: ObjectId(1),
        })
        .unwrap();
    assert!(scene.object(ObjectId(1)).unwrap().material.is_none());
    assert_eq!(
        scene.object(ObjectId(2)).unwrap().material.as_deref(),
        Some("Paint")
    );
}

#[test]
fn material_validation_and_srgb_round_trip_are_deterministic() {
    let mut scene = Scene::default();
    let invalid = Material {
        name: "Bad".into(),
        base_color: [0.0; 4],
        metallic: 0.0,
        roughness: 0.5,
        emission_color: [0.0; 3],
        emission_strength: f32::NAN,
        ambient_occlusion: 1.0,
        base_color_texture: None,
        normal_texture: None,
        height_texture: None,
        normal_scale: 1.0,
        height_scale: 0.05,
        blend_mode: Default::default(),
        transmission: 0.0,
    };
    assert!(matches!(
        scene.execute(Command::CreateMaterial { material: invalid }),
        Err(EzeeError::InvalidArgument(_))
    ));
    for value in [0.0, 0.003, 0.018, 0.18, 0.5, 1.0] {
        assert!((linear_to_srgb(srgb_to_linear(value)) - value).abs() < 0.00001);
    }
    let invalid_name = Material {
        name: "".into(),
        ..Material::default()
    };
    assert!(matches!(
        scene.execute(Command::CreateMaterial {
            material: invalid_name
        }),
        Err(EzeeError::InvalidArgument(_))
    ));
}

#[test]
fn legacy_materials_migrate_without_rewriting_and_round_trip_history() {
    let scene = scene_with_two_users();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("materials.ezee");
    for version in 1..=3 {
        let mut legacy = serde_json::to_value(&scene).unwrap();
        legacy["schema_version"] = version.into();
        for material in legacy["contents"]["materials"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            let material = material.as_object_mut().unwrap();
            for channel in ["emission_color", "emission_strength", "ambient_occlusion"] {
                material.remove(channel);
            }
        }
        let bytes = serde_json::to_vec(&legacy).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let mut migrated = Scene::open(&path).unwrap();
        assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
        assert_eq!(migrated.project_id, scene.project_id);
        assert_eq!(migrated.revision, scene.revision);
        assert_eq!(
            migrated.object(ObjectId(1)).unwrap().material.as_deref(),
            Some("Paint")
        );
        assert_eq!(migrated.materials()["Paint"].emission_strength, 0.0);
        assert_eq!(migrated.materials()["Paint"].ambient_occlusion, 1.0);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let before = migrated.digest().unwrap();
        let mut edited = migrated.materials()["Paint"].clone();
        edited.emission_color = [0.2, 0.5, 0.9];
        edited.emission_strength = 3.0;
        migrated
            .execute(Command::SetMaterial {
                name: "Paint".into(),
                material: edited,
            })
            .unwrap();
        let after = migrated.digest().unwrap();
        migrated.undo().unwrap();
        assert_eq!(migrated.digest().unwrap(), before);
        migrated.redo().unwrap();
        assert_eq!(migrated.digest().unwrap(), after);
        migrated.save(&path).unwrap();
        assert_eq!(Scene::open(&path).unwrap().digest().unwrap(), after);
    }
}

#[test]
fn bad_material_edits_and_rename_collisions_roll_back_complete_batches() {
    let mut scene = scene_with_two_users();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Other".into(),
                ..Material::default()
            },
        })
        .unwrap();
    let original = serde_json::to_value(&scene).unwrap();
    let mut rename = scene.materials()["Paint"].clone();
    rename.name = "Other".into();
    assert!(scene
        .execute(Command::SetMaterial {
            name: "Paint".into(),
            material: rename
        })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    let mut invalid = scene.materials()["Paint"].clone();
    invalid.ambient_occlusion = 1.1;
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::UnassignMaterial {
                    object_id: ObjectId(1)
                },
                Command::SetMaterial {
                    name: "Paint".into(),
                    material: invalid
                },
            ],
            false
        )
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
    assert!(matches!(
        scene.execute(Command::SetMaterial {
            name: "Missing".into(),
            material: Material::default()
        }),
        Err(EzeeError::MaterialNotFound(_))
    ));
    assert_eq!(serde_json::to_value(&scene).unwrap(), original);
}

#[test]
fn face_material_slots_assign_clear_remove_and_undo() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    for name in ["Red", "Blue"] {
        scene
            .execute(Command::CreateMaterial {
                material: Material {
                    name: name.into(),
                    ..Material::default()
                },
            })
            .unwrap();
    }
    scene
        .execute(Command::AddMaterialSlot {
            object_id: ObjectId(1),
            material: "Red".into(),
        })
        .unwrap();
    scene
        .execute(Command::AddMaterialSlot {
            object_id: ObjectId(1),
            material: "Blue".into(),
        })
        .unwrap();
    scene
        .execute(Command::AssignFaceMaterial {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(9), ezee_core::ComponentId(10)],
            slot: 1,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.material_slots, vec!["Red", "Blue"]);
    assert_eq!(
        object
            .mesh
            .face(ezee_core::ComponentId(9))
            .unwrap()
            .material_slot,
        Some(1)
    );
    assert_eq!(
        object
            .mesh
            .face(ezee_core::ComponentId(10))
            .unwrap()
            .material_slot,
        Some(1)
    );
    assert!(
        scene.summary().unwrap()["objects"][0]["face_material_slots"]
            .as_array()
            .unwrap()
            .len()
            >= 2
    );
    scene
        .execute(Command::ClearFaceMaterial {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(9)],
        })
        .unwrap();
    assert!(scene
        .object(ObjectId(1))
        .unwrap()
        .mesh
        .face(ezee_core::ComponentId(9))
        .unwrap()
        .material_slot
        .is_none());
    scene
        .execute(Command::RemoveMaterialSlot {
            object_id: ObjectId(1),
            slot: 1,
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(object.material_slots, vec!["Red"]);
    assert!(object
        .mesh
        .face(ezee_core::ComponentId(10))
        .unwrap()
        .material_slot
        .is_none());
    scene.undo().unwrap();
    assert_eq!(scene.object(ObjectId(1)).unwrap().material_slots.len(), 2);
}

#[test]
fn schema_12_material_assignment_migrates_to_first_slot() {
    let scene = scene_with_two_users();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("schema12.ezee");
    let mut legacy = serde_json::to_value(&scene).unwrap();
    legacy["schema_version"] = 12.into();
    for object in legacy["contents"]["objects"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        object.as_object_mut().unwrap().remove("material_slots");
    }
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(
        migrated.object(ObjectId(1)).unwrap().material_slots,
        vec!["Paint"]
    );
    assert_eq!(
        migrated.object(ObjectId(2)).unwrap().material_slots,
        vec!["Paint"]
    );
}

#[test]
fn uv0_box_projection_and_project_relative_texture_diagnostics_are_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("textured.ezee");
    let texture = dir.path().join("paint.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([128, 64, 255, 255]))
        .save(&texture)
        .unwrap();
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Textured".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Paint".into(),
                base_color_texture: Some(TextureRef {
                    path: "paint.png".into(),
                    color_space: TextureColorSpace::Srgb,
                }),
                ..Material::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Paint".into(),
        })
        .unwrap();
    scene.save_as(&path).unwrap();
    let first = scene.load_assets();
    assert_eq!(first.diagnostics[0].status, "ready");
    assert_eq!(first.diagnostics[0].dimensions, Some([2, 2]));
    assert_eq!(
        first.diagnostics[0].objects_without_complete_uv0,
        vec![ObjectId(1)]
    );
    let image = first.images.values().next().unwrap();
    assert!((image.sample([0.25, 0.75])[0] - srgb_to_linear(0.5)).abs() < 0.01);
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    assert!(scene.load_assets().diagnostics[0]
        .objects_without_complete_uv0
        .is_empty());
    assert_eq!(scene.object(ObjectId(1)).unwrap().mesh.uv0.len(), 6);
    let bad = TextureRef {
        path: "../outside.png".into(),
        color_space: TextureColorSpace::Srgb,
    };
    let mut edited = scene.materials()["Paint"].clone();
    edited.base_color_texture = Some(bad);
    assert!(scene
        .execute(Command::SetMaterial {
            name: "Paint".into(),
            material: edited,
        })
        .is_err());
}
