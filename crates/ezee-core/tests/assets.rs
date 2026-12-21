use ezee_core::{
    Command, ManagedImage, Material, ObjectId, Scene, TextureColorSpace, TextureRef, Transform,
};
use serde_json::json;

fn textured_scene(path: &str) -> Scene {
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
                base_color: [1.0; 4],
                base_color_texture: Some(TextureRef {
                    path: path.into(),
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
    scene
}

#[test]
fn png_sampling_preserves_uv_origin_seams_alpha_and_linear_light_filtering() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::from_raw(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 255, 0,
        ],
    )
    .unwrap()
    .save(dir.path().join("color.png"))
    .unwrap();
    let mut scene = textured_scene("color.png");
    scene.save_as(dir.path().join("scene.ezee")).unwrap();
    let assets = scene.load_assets();
    let image = assets.images.values().next().unwrap();
    assert_eq!(image.sample([0.25, 0.75]), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(image.sample([0.25, 0.25]), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(image.sample([1.25, -0.75]), image.sample([0.25, 0.25]));
    assert_eq!(&image.sample([0.5, 0.5])[..3], &[0.5, 0.5, 0.5]);
    assert_eq!(&image.sample([0.0, 0.25])[..3], &[0.5, 0.5, 1.0]);
    assert!((image.sample([0.5, 0.5])[3] - 638.0 / 1020.0).abs() < 0.00001);
    assert_eq!(image.sample([f32::NAN, 0.0]), [1.0; 4]);
    image::RgbaImage::from_raw(2, 1, vec![128, 128, 128, 255, 255, 255, 255, 255])
        .unwrap()
        .save(dir.path().join("gray.png"))
        .unwrap();
    let mut edited = scene.materials()["Paint"].clone();
    edited.base_color_texture.as_mut().unwrap().path = "gray.png".into();
    scene
        .execute(Command::SetMaterial {
            name: "Paint".into(),
            material: edited.clone(),
        })
        .unwrap();
    let image = scene.load_assets().images.into_values().next().unwrap();
    assert!(
        (image.sample([0.5, 0.5])[0] - (ezee_core::srgb_to_linear(128.0 / 255.0) + 1.0) / 2.0)
            .abs()
            < 0.00001
    );
    edited.base_color_texture.as_mut().unwrap().color_space = TextureColorSpace::Linear;
    scene
        .execute(Command::SetMaterial {
            name: "Paint".into(),
            material: edited,
        })
        .unwrap();
    let image = scene.load_assets().images.into_values().next().unwrap();
    assert!((image.sample([0.25, 0.5])[0] - 128.0 / 255.0).abs() < 0.00001);
}

#[test]
fn jpeg_decodes_shared_files_once_and_disk_changes_require_no_scene_mutation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("paint.jpg");
    image::RgbImage::from_pixel(2, 2, image::Rgb([128, 128, 128]))
        .save(&path)
        .unwrap();
    let mut scene = textured_scene("paint.jpg");
    let mut copy = scene.materials()["Paint"].clone();
    copy.name = "Copy".into();
    scene
        .execute(Command::CreateMaterial { material: copy })
        .unwrap();
    scene.save_as(dir.path().join("scene.ezee")).unwrap();
    let before = scene.summary().unwrap();
    let first = scene.load_assets();
    assert_eq!(first.images.len(), 1);
    assert_eq!(first.diagnostics.len(), 2);
    assert_eq!(
        first.diagnostics[0].content_digest,
        first.diagnostics[1].content_digest
    );
    let image = first.images.values().next().unwrap();
    assert_eq!(
        image.sample([0.5, 0.5])[3],
        1.0,
        "JPEG has opaque linear alpha"
    );
    assert!((image.sample([0.5, 0.5])[0] - ezee_core::srgb_to_linear(128.0 / 255.0)).abs() < 0.02);
    image::RgbImage::from_pixel(2, 2, image::Rgb([255, 255, 255]))
        .save(&path)
        .unwrap();
    let changed = scene.load_assets();
    assert_ne!(
        first.diagnostics[0].content_digest,
        changed.diagnostics[0].content_digest
    );
    assert_eq!(scene.summary().unwrap(), before);
    std::fs::remove_file(path).unwrap();
    assert!(scene
        .load_assets()
        .diagnostics
        .iter()
        .all(|d| d.status == "missing"));
    assert_eq!(scene.summary().unwrap(), before);
}

#[test]
fn asset_diagnostics_include_per_face_material_slot_users() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]))
        .save(dir.path().join("paint.png"))
        .unwrap();
    let mut scene = textured_scene("paint.png");
    let mut slot_material = scene.materials()["Paint"].clone();
    slot_material.name = "Face paint".into();
    scene
        .execute(Command::CreateMaterial {
            material: slot_material,
        })
        .unwrap();
    scene
        .execute(Command::AddMaterialSlot {
            object_id: ObjectId(1),
            material: "Face paint".into(),
        })
        .unwrap();
    scene
        .execute(Command::AssignFaceMaterial {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(9)],
            slot: 0,
        })
        .unwrap();
    scene.save_as(dir.path().join("scene.ezee")).unwrap();
    let assets = scene.load_assets();
    let diagnostic = assets
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.material == "Face paint")
        .unwrap();
    assert_eq!(diagnostic.status, "ready");
    assert_eq!(diagnostic.object_ids, [ObjectId(1)]);
    assert_eq!(diagnostic.objects_without_complete_uv0, [ObjectId(1)]);
    assert_eq!(assets.images.len(), 1);
}

#[test]
fn unsaved_save_as_failure_reopen_and_relocation_use_explicit_project_context() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]))
        .save(a.path().join("paint.png"))
        .unwrap();
    let mut scene = textured_scene("paint.png");
    assert_eq!(scene.load_assets().diagnostics[0].status, "unresolved");
    let content = scene.summary().unwrap();
    let path = a.path().join("scene.ezee");
    scene.save_as(&path).unwrap();
    assert_eq!(scene.load_assets().diagnostics[0].status, "ready");
    assert_eq!(scene.summary().unwrap(), content);
    assert!(scene.save_as(b.path().join("missing/scene.ezee")).is_err());
    assert_eq!(scene.project_path(), Some(path.as_path()));
    assert_eq!(scene.load_assets().diagnostics[0].status, "ready");
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.load_assets().diagnostics[0].status, "ready");
    scene.save_as(b.path().join("scene.ezee")).unwrap();
    assert_eq!(scene.load_assets().diagnostics[0].status, "missing");
    assert_eq!(scene.summary().unwrap(), content);
}

#[test]
fn portable_paths_corrupt_images_and_resource_limits_produce_diagnostics() {
    let mut scene = Scene::default();
    for path in [
        "",
        "../out.png",
        "/out.png",
        "C:/out.png",
        "C:\\out.png",
        "a\\b.png",
        "a//b.png",
        "./a.png",
        "a/../b.png",
        "a\u{0}.png",
    ] {
        assert!(
            scene
                .execute(Command::CreateMaterial {
                    material: Material {
                        base_color_texture: Some(TextureRef {
                            path: path.into(),
                            color_space: TextureColorSpace::Srgb
                        }),
                        ..Material::default()
                    }
                })
                .is_err(),
            "accepted {path:?}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.png");
    scene = textured_scene("file.png");
    scene.save_as(dir.path().join("scene.ezee")).unwrap();
    std::fs::write(&path, b"invalid image").unwrap();
    assert_eq!(
        scene.load_assets().diagnostics[0].status,
        "unsupported_format"
    );
    std::fs::write(&path, b"\x89PNG\r\n\x1a\n").unwrap();
    assert_eq!(scene.load_assets().diagnostics[0].status, "decode_error");
    image::RgbaImage::from_pixel(4097, 1, image::Rgba([255; 4]))
        .save(&path)
        .unwrap();
    assert_eq!(scene.load_assets().diagnostics[0].status, "too_large");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(32 * 1024 * 1024 + 1)
        .unwrap();
    assert_eq!(scene.load_assets().diagnostics[0].status, "too_large");
}

#[test]
fn schema_four_migrates_without_inventing_uvs_or_altering_materials_and_modifiers() {
    let dir = tempfile::tempdir().unwrap();
    let mut scene = textured_scene("paint.png");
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
    let mut legacy = serde_json::to_value(&scene).unwrap();
    legacy["schema_version"] = 4.into();
    legacy["contents"]["materials"]["Paint"]
        .as_object_mut()
        .unwrap()
        .remove("base_color_texture");
    let bytes = serde_json::to_vec(&legacy).unwrap();
    let path = dir.path().join("legacy.ezee");
    std::fs::write(&path, &bytes).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(migrated.project_id, scene.project_id);
    assert_eq!(
        migrated.object(ObjectId(1)).unwrap().modifiers,
        scene.object(ObjectId(1)).unwrap().modifiers
    );
    assert!(migrated.object(ObjectId(1)).unwrap().mesh.uv0.is_empty());
    assert!(migrated.materials()["Paint"].base_color_texture.is_none());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn malformed_legacy_material_returns_error_instead_of_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let mut legacy = serde_json::to_value(Scene::default()).unwrap();
    legacy["schema_version"] = 4.into();
    legacy["contents"]["materials"] = json!({"Broken": 3});
    let path = dir.path().join("malformed-legacy.ezee");
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

    let error = Scene::open(path).expect_err("malformed migration should return an error");
    assert!(
        matches!(error, ezee_core::EzeeError::InvalidArgument(message)
        if message.contains("materials values must be objects"))
    );
}

#[test]
fn managed_normal_and_height_textures_validate_and_survive_cleanup() {
    let managed: ManagedImage = serde_json::from_value(json!({
        "png_base64": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP476DwHwAGAAJfNM1AwAAAAABJRU5ErkJggg=="
    }))
    .unwrap();
    let unused: ManagedImage = serde_json::from_value(json!({
        "png_base64": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNQcPj/HwAEQgJfMvKOtQAAAABJRU5ErkJggg=="
    }))
    .unwrap();
    let managed_key = managed.key();
    let unused_key = unused.key();

    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Textured normals".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Normal map".into(),
                normal_texture: Some(TextureRef {
                    path: "normal.png".into(),
                    color_space: TextureColorSpace::Linear,
                }),
                height_texture: Some(TextureRef {
                    path: "height.png".into(),
                    color_space: TextureColorSpace::Linear,
                }),
                ..Material::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Normal map".into(),
        })
        .unwrap();
    let mut document = serde_json::to_value(scene).unwrap();
    document["contents"]["materials"]["Normal map"]["normal_texture"]["path"] =
        json!(managed_key.clone());
    document["contents"]["materials"]["Normal map"]["height_texture"]["path"] =
        json!(managed_key.clone());
    document["contents"]["managed_images"] = json!({
        managed_key.clone(): managed,
        unused_key.clone(): unused,
    });
    let mut missing_document = document.clone();
    missing_document["contents"]["managed_images"] = json!({});
    let missing_scene: Scene = serde_json::from_value(missing_document).unwrap();
    assert!(matches!(
        missing_scene.validate(),
        Err(ezee_core::EzeeError::InvalidArgument(message))
            if message.contains("managed texture reference")
    ));
    let mut scene: Scene = serde_json::from_value(document).unwrap();
    scene.validate().unwrap();

    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [0.1, 0.0, 0.0],
                ..Transform::default()
            },
        })
        .unwrap();
    assert!(scene.managed_images().contains_key(&managed_key));
    assert!(!scene.managed_images().contains_key(&unused_key));
}
