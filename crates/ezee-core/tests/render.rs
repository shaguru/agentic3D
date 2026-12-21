use ezee_core::{
    Command, EzeeError, LightPreset, MaterialBlendMode, ObjectId, PointLight, RenderCamera,
    RenderControl, RenderProjection, RenderSettings, Scene,
};
use serde_json::json;

fn settings() -> RenderSettings {
    RenderSettings {
        camera: RenderCamera {
            position: [4.0, -5.0, 3.0],
            target: [0.0; 3],
            up: [0.0, 0.0, 1.0],
            fov_degrees: 50.0,
            ..RenderCamera::default()
        },
        lights: vec![PointLight {
            name: "Key".into(),
            position: [3.0, -4.0, 6.0],
            color: [1.0, 0.9, 0.8],
            intensity: 80.0,
        }],
        environment: [0.02, 0.03, 0.05],
        width: 64,
        height: 48,
        samples: 2,
        max_bounces: 2,
        seed: 42,
    }
}

fn fixture() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Metadata cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::SetRenderSettings {
            settings: settings(),
        })
        .unwrap();
    scene
}

// A 16 x 12 average hash of the displayed (sRGB) image. Each bit represents a
// 4 x 4 block whose mean luma is above the whole image's mean. Integer math
// makes the comparator independent of resampling libraries and rounding modes.
fn fixture_image_hash(image: &ezee_core::RenderImage) -> [u16; 12] {
    assert_eq!((image.width, image.height), (64, 48));
    assert_eq!(image.pixels.len(), 64 * 48 * 4);
    let mut blocks = [[0u32; 16]; 12];
    for (index, rgba) in image.pixels.chunks_exact(4).enumerate() {
        let [r, g, b] = [rgba[0], rgba[1], rgba[2]].map(u32::from);
        blocks[index / (64 * 4)][(index % 64) / 4] += 54 * r + 183 * g + 19 * b;
    }
    let total: u32 = blocks.iter().flatten().sum();
    blocks.map(|row| {
        row.into_iter().enumerate().fold(0u16, |bits, (x, luma)| {
            bits | (u16::from(luma * 192 > total) << x)
        })
    })
}

#[test]
fn seeded_cube_matches_perceptual_baseline_and_rejects_shifted_camera() {
    // Leftmost block is the least-significant bit. At most two of 192 blocks
    // may cross the threshold to allow small variations along antialiased edges.
    // Intentional framing/tone changes need visual review before rebaselining.
    const GOLDEN: [u16; 12] = [
        0, 0, 0, 0x0180, 0x07e0, 0x07e0, 0x07e0, 0x03e0, 0x01c0, 0, 0, 0,
    ];
    const MAX_DISTANCE: u32 = 2;
    let distance = |hash: [u16; 12]| -> u32 {
        hash.iter()
            .zip(GOLDEN)
            .map(|(v, g)| (v ^ g).count_ones())
            .sum()
    };
    let scene = fixture();
    let actual = fixture_image_hash(&scene.render().unwrap());
    let bits = distance(actual);
    assert!(
        bits <= MAX_DISTANCE,
        "cube hash {actual:04x?}: {bits}/192 bits differ (allowed {MAX_DISTANCE})"
    );

    let mut shifted = settings();
    shifted.camera.target = [2.0, 0.0, 0.0];
    let wrong = fixture_image_hash(&ezee_core::render_scene(&scene, &shifted).unwrap());
    assert!(
        distance(wrong) > MAX_DISTANCE,
        "shifted camera incorrectly matched: {wrong:04x?}"
    );
}

#[test]
fn transient_orthographic_projection_renders_without_mutating_scene() {
    let scene = fixture();
    let before = scene.digest().unwrap();
    let mut settings = settings();
    settings.width = 40;
    settings.height = 30;
    let control = RenderControl::default();
    let first = ezee_core::render_with_projection_at(
        &scene,
        &settings,
        scene.current_frame,
        &control,
        RenderProjection::Orthographic { vertical_span: 6.0 },
    )
    .unwrap();
    let second = ezee_core::render_with_projection_at(
        &scene,
        &settings,
        scene.current_frame,
        &RenderControl::default(),
        RenderProjection::Orthographic { vertical_span: 6.0 },
    )
    .unwrap();
    assert_eq!((first.width, first.height), (40, 30));
    assert_eq!(first.digest, second.digest);
    assert_eq!(scene.digest().unwrap(), before);
    assert!(matches!(
        ezee_core::render_with_projection_at(
            &scene,
            &settings,
            scene.current_frame,
            &RenderControl::default(),
            RenderProjection::Orthographic { vertical_span: 0.0 },
        ),
        Err(EzeeError::InvalidArgument(message)) if message.contains("vertical_span")
    ));
}

#[test]
fn deterministic_cpu_render_is_saved_as_a_valid_png_and_refuses_accidental_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Render cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::SetRenderSettings {
            settings: settings(),
        })
        .unwrap();
    let changed_digest = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.render_settings, RenderSettings::default());
    scene.redo().unwrap();
    assert_eq!(scene.render_settings, settings());
    assert_eq!(scene.digest().unwrap(), changed_digest);
    let first = scene.render().unwrap();
    let second = scene.render().unwrap();
    assert_eq!(first.digest, second.digest);
    assert_eq!(first.pixels, second.pixels);
    assert_eq!(first.triangle_count, 12);
    let path = dir.path().join("render.png");
    first.save_png(&path, false).unwrap();
    assert!(matches!(
        first.save_png(&path, false),
        Err(EzeeError::Io(_))
    ));
    first.save_png(&path, true).unwrap();
    let decoded = image::ImageReader::open(&path).unwrap().decode().unwrap();
    assert_eq!((decoded.width(), decoded.height()), (64, 48));
    assert!(first.save_png(dir.path().join("render.jpg"), true).is_err());
}

#[test]
fn material_emission_and_base_color_texture_reach_the_same_render_path() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
        .save(dir.path().join("red.png"))
        .unwrap();
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Red".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: ezee_core::Material {
                name: "Light".into(),
                base_color: [1.0; 4],
                emission_color: [0.1, 0.0, 0.0],
                emission_strength: 2.0,
                base_color_texture: Some(ezee_core::TextureRef {
                    path: "red.png".into(),
                    color_space: ezee_core::TextureColorSpace::Srgb,
                }),
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Light".into(),
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene.save_as(dir.path().join("scene.ezee")).unwrap();
    scene.render_settings = settings();
    let rendered = scene.render().unwrap();
    assert!(rendered
        .pixels
        .chunks_exact(4)
        .any(|p| p[0] > p[1] + 10 && p[0] > p[2] + 10));
    assert_eq!(rendered.assets[0].status, "ready");
}

#[test]
fn normal_and_height_maps_change_cpu_shading_and_validate_linear_inputs() {
    let directory = tempfile::tempdir().unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 128, 128, 255]))
        .save(directory.path().join("normal.png"))
        .unwrap();
    let mut height = image::RgbaImage::new(4, 4);
    for (x, _, pixel) in height.enumerate_pixels_mut() {
        let value = if x % 2 == 0 { 255 } else { 0 };
        *pixel = image::Rgba([value, value, value, 255]);
    }
    height.save(directory.path().join("height.png")).unwrap();

    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Mapped plane".into(),
            width: 2.0,
            length: 2.0,
            segments_x: 2,
            segments_y: 2,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: ezee_core::Material {
                name: "Mapped".into(),
                base_color: [0.5, 0.5, 0.5, 1.0],
                normal_texture: Some(ezee_core::TextureRef {
                    path: "normal.png".into(),
                    color_space: ezee_core::TextureColorSpace::Linear,
                }),
                height_texture: Some(ezee_core::TextureRef {
                    path: "height.png".into(),
                    color_space: ezee_core::TextureColorSpace::Linear,
                }),
                normal_scale: 1.0,
                height_scale: 0.1,
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Mapped".into(),
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 1.0,
        })
        .unwrap();
    scene.save_as(directory.path().join("mapped.ezee")).unwrap();
    let settings = RenderSettings {
        width: 32,
        height: 24,
        samples: 1,
        max_bounces: 0,
        lights: vec![PointLight {
            name: "Map key".into(),
            position: [2.0, -2.0, 4.0],
            intensity: 70.0,
            ..Default::default()
        }],
        ..RenderSettings::default()
    };
    let mapped = ezee_core::render_scene(&scene, &settings).unwrap();
    scene
        .execute(Command::SetMaterial {
            name: "Mapped".into(),
            material: ezee_core::Material {
                name: "Mapped".into(),
                base_color: [0.5, 0.5, 0.5, 1.0],
                ..Default::default()
            },
        })
        .unwrap();
    let flat = ezee_core::render_scene(&scene, &settings).unwrap();
    assert_ne!(mapped.digest, flat.digest);

    let before = scene.summary().unwrap();
    let invalid = scene.execute(Command::SetMaterial {
        name: "Mapped".into(),
        material: ezee_core::Material {
            name: "Mapped".into(),
            normal_texture: Some(ezee_core::TextureRef {
                path: "normal.png".into(),
                color_space: ezee_core::TextureColorSpace::Srgb,
            }),
            ..Default::default()
        },
    });
    assert!(invalid.is_err());
    assert_eq!(scene.summary().unwrap(), before);
}

#[test]
fn alpha_mask_skips_surface_rays_without_enabling_blended_transmission() {
    let mut scene = fixture();
    scene
        .execute(Command::CreateMaterial {
            material: ezee_core::Material {
                name: "Masked".into(),
                base_color: [0.8, 0.2, 0.1, 0.0],
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Masked".into(),
        })
        .unwrap();
    let masked = scene.render().unwrap();
    let background = masked
        .pixels
        .chunks_exact(4)
        .map(|pixel| pixel[..3].to_vec())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        background.len(),
        1,
        "masked rays should see one environment"
    );

    scene
        .execute(Command::SetMaterial {
            name: "Masked".into(),
            material: ezee_core::Material {
                name: "Masked".into(),
                base_color: [0.8, 0.2, 0.1, 1.0],
                ..Default::default()
            },
        })
        .unwrap();
    let opaque = scene.render().unwrap();
    assert_ne!(masked.pixels, opaque.pixels);
}

#[test]
fn blended_material_composites_deterministically_and_transmits_environment() {
    let mut scene = fixture();
    scene
        .execute(Command::CreateMaterial {
            material: ezee_core::Material {
                name: "Blend".into(),
                base_color: [0.9, 0.1, 0.05, 0.5],
                blend_mode: MaterialBlendMode::Blend,
                transmission: 0.0,
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Blend".into(),
        })
        .unwrap();
    let first = scene.render().unwrap();
    let second = scene.render().unwrap();
    assert_eq!(first.pixels, second.pixels);

    scene
        .execute(Command::SetMaterial {
            name: "Blend".into(),
            material: ezee_core::Material {
                name: "Blend".into(),
                base_color: [0.9, 0.1, 0.05, 1.0],
                blend_mode: MaterialBlendMode::Opaque,
                ..Default::default()
            },
        })
        .unwrap();
    let opaque = scene.render().unwrap();
    assert_ne!(first.pixels, opaque.pixels);
}

#[test]
fn render_control_reports_rows_and_cancellation_without_partial_output() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    let mut settings = settings();
    settings.width = 128;
    settings.height = 128;
    settings.samples = 1;
    let control = RenderControl::default();
    control
        .cancelled
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(matches!(
        ezee_core::render_with_control(&scene, &settings, &control),
        Err(EzeeError::RenderCancelled)
    ));
    assert_eq!(
        control
            .completed_rows
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
    control
        .cancelled
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let image = ezee_core::render_with_control(&scene, &settings, &control).unwrap();
    assert_eq!(
        control
            .completed_rows
            .load(std::sync::atomic::Ordering::Relaxed),
        settings.height
    );
    assert_eq!(
        image.pixels.len(),
        (settings.width * settings.height * 4) as usize
    );
}

#[test]
fn render_artifact_metadata_records_reproducibility_contract() {
    let scene = fixture();
    let image = ezee_core::render_scene(&scene, &scene.render_settings).unwrap();
    let metadata = ezee_core::RenderFrameMetadata::from_image(
        &scene,
        &scene.render_settings,
        scene.current_frame,
        &image,
        Some("artifact.png".into()),
    );
    assert_eq!(metadata.application_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(metadata.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(metadata.platform, std::env::consts::OS);
    assert_eq!(metadata.renderer, ezee_core::RENDERER_NAME);
    assert_eq!(metadata.seed, scene.render_settings.seed);
    assert_eq!(metadata.digest, image.digest);
    assert_eq!(metadata.path.as_deref(), Some("artifact.png"));
}

#[test]
fn cpu_render_resolves_face_material_slots_and_object_fallback() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Slot render".into(),
            size: 2.0,
        })
        .unwrap();
    for (name, color) in [
        ("Red", [0.9, 0.05, 0.02, 1.0]),
        ("Blue", [0.02, 0.05, 0.9, 1.0]),
    ] {
        scene
            .execute(Command::CreateMaterial {
                material: ezee_core::Material {
                    name: name.into(),
                    base_color: color,
                    ..Default::default()
                },
            })
            .unwrap();
    }
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Red".into(),
        })
        .unwrap();
    let settings = RenderSettings {
        width: 24,
        height: 16,
        samples: 1,
        max_bounces: 0,
        ..RenderSettings::default()
    };
    let fallback = ezee_core::render_scene(&scene, &settings).unwrap();
    scene
        .execute(Command::AddMaterialSlot {
            object_id: ObjectId(1),
            material: "Blue".into(),
        })
        .unwrap();
    scene
        .execute(Command::AssignFaceMaterial {
            object_id: ObjectId(1),
            face_ids: (9..=14).map(ezee_core::ComponentId).collect(),
            slot: 0,
        })
        .unwrap();
    let slotted = ezee_core::render_scene(&scene, &settings).unwrap();
    assert_ne!(fallback.digest, slotted.digest);
}

#[test]
fn frame_range_render_is_numbered_atomic_and_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Range".into(),
            size: 2.0,
        })
        .unwrap();
    let settings = RenderSettings {
        width: 24,
        height: 16,
        samples: 1,
        max_bounces: 0,
        ..RenderSettings::default()
    };
    let control = ezee_core::RenderControl::default();
    let mut index = 0;
    let frames =
        ezee_core::render_frame_range(&scene, &settings, 0.0, 2.0, 1.0, &control, |_, image| {
            let path = dir.path().join(format!("frame_{index:06}.png"));
            index += 1;
            image.save_png(&path, false)?;
            Ok(path.to_string_lossy().into_owned())
        })
        .unwrap();
    assert_eq!(frames.len(), 3);
    assert_eq!(
        control
            .completed_frames
            .load(std::sync::atomic::Ordering::Relaxed),
        3
    );
    assert!(dir.path().join("frame_000000.png").exists());
    let second = ezee_core::render_frame_range(
        &scene,
        &settings,
        0.0,
        2.0,
        1.0,
        &ezee_core::RenderControl::default(),
        |_, image| Ok(image.digest.clone()),
    )
    .unwrap();
    assert_eq!(
        frames.iter().map(|frame| &frame.digest).collect::<Vec<_>>(),
        second.iter().map(|frame| &frame.digest).collect::<Vec<_>>()
    );
}

#[test]
fn render_settings_are_validated_transactionally_persisted_and_migrated() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let mut invalid = settings();
    invalid.width = 0;
    assert!(scene
        .execute(Command::SetRenderSettings { settings: invalid })
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    scene
        .execute(Command::SetRenderSettings {
            settings: settings(),
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.ezee");
    scene.save_as(&path).unwrap();
    let reopened = Scene::open(&path).unwrap();
    assert_eq!(reopened.render_settings, settings());
    let mut legacy = serde_json::to_value(&scene).unwrap();
    legacy["schema_version"] = 4.into();
    legacy.as_object_mut().unwrap().remove("render_settings");
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.render_settings, RenderSettings::default());
}

#[test]
fn light_presets_are_exact_deterministic_and_preserve_nonlighting_settings() {
    let mut settings = settings();
    settings.camera.position = [8.0, -6.0, 4.0];
    settings.camera.target = [1.0, 2.0, -0.5];
    settings.camera.up = [1.0, 0.0, 0.0];
    settings.camera.fov_degrees = 137.0;
    settings.width = 123;
    settings.height = 77;
    settings.samples = 7;
    settings.max_bounces = 4;
    settings.seed = u64::MAX - 5;
    let preserved = (
        settings.camera.clone(),
        settings.width,
        settings.height,
        settings.samples,
        settings.max_bounces,
        settings.seed,
    );
    let mut snapshots = Vec::new();
    for preset in [
        LightPreset::Studio,
        LightPreset::ThreePoint,
        LightPreset::Product,
        LightPreset::Overcast,
    ] {
        settings.apply_light_preset(preset).unwrap();
        settings.validate().unwrap();
        assert_eq!(
            (
                settings.camera.clone(),
                settings.width,
                settings.height,
                settings.samples,
                settings.max_bounces,
                settings.seed,
            ),
            preserved
        );
        assert!((1..=3).contains(&settings.lights.len()));
        let names: std::collections::BTreeSet<_> =
            settings.lights.iter().map(|light| &light.name).collect();
        assert_eq!(names.len(), settings.lights.len());
        snapshots.push((preset, settings.environment, settings.lights.clone()));
    }
    let expected: Vec<(LightPreset, [f32; 3], Vec<PointLight>)> = serde_json::from_value(json!([
        ["studio", [0.08, 0.10, 0.14], [
            {"name":"Studio Key", "position":[4,-4,6], "color":[1,0.95,0.9], "intensity":250},
            {"name":"Studio Fill", "position":[-4,-2,3], "color":[0.75,0.85,1], "intensity":90}
        ]],
        ["three_point", [0.015, 0.02, 0.03], [
            {"name":"Key", "position":[4,-4,5], "color":[1,0.88,0.75], "intensity":300},
            {"name":"Fill", "position":[-4,-2,2], "color":[0.65,0.8,1], "intensity":80},
            {"name":"Rim", "position":[1,4,5], "color":[1,1,1], "intensity":400}
        ]],
        ["product", [0.18, 0.18, 0.18], [
            {"name":"Product Key", "position":[3,-4,5], "color":[1,1,1], "intensity":350},
            {"name":"Product Fill", "position":[-4,-2,3], "color":[1,1,1], "intensity":225}
        ]],
        ["overcast", [0.35, 0.4, 0.5], [
            {"name":"Overcast Sky", "position":[0,-1,8], "color":[0.9,0.95,1], "intensity":100}
        ]]
    ]))
    .unwrap();
    assert_eq!(snapshots, expected);
    for (index, (_, environment, lights)) in snapshots.iter().enumerate() {
        for (_, other_environment, other_lights) in snapshots.iter().skip(index + 1) {
            assert!(environment != other_environment || lights != other_lights);
        }
    }
    let mut repeated = RenderSettings::default();
    repeated
        .apply_light_preset(LightPreset::ThreePoint)
        .unwrap();
    let first = repeated.clone();
    repeated
        .apply_light_preset(LightPreset::ThreePoint)
        .unwrap();
    assert_eq!(repeated, first);
}

#[test]
fn light_preset_validation_is_atomic_and_command_schema_is_strict() {
    let mut invalid = settings();
    invalid.width = 0;
    let before = invalid.clone();
    assert!(invalid.apply_light_preset(LightPreset::Studio).is_err());
    assert_eq!(invalid, before);

    let command: Command = serde_json::from_value(json!({
        "command": "render.apply_light_preset",
        "args": {"preset": "three_point"}
    }))
    .unwrap();
    assert!(matches!(
        command,
        Command::ApplyLightPreset {
            preset: LightPreset::ThreePoint
        }
    ));
    assert!(serde_json::from_value::<Command>(json!({
        "command": "render.apply_light_preset",
        "args": {}
    }))
    .is_err());
    for preset in [json!("sunny"), json!("Studio"), json!(null), json!(1)] {
        assert!(serde_json::from_value::<Command>(json!({
            "command": "render.apply_light_preset",
            "args": {"preset": preset}
        }))
        .is_err());
    }
    assert!(serde_json::from_value::<Command>(json!({
        "command": "render.apply_light_preset",
        "args": {"preset": "studio", "extra": true}
    }))
    .is_err());
    let discovery = ezee_core::discover_commands(Some("render.apply_light_preset"), true).unwrap();
    let schema = &discovery["commands"][0]["input_schema"];
    assert_eq!(schema["required"], json!(["preset"]));
    let preset_definition = schema["properties"]["preset"]["$ref"]
        .as_str()
        .and_then(|reference| reference.strip_prefix("#/definitions/"))
        .expect("preset schema must reference a local definition");
    assert_eq!(
        schema["definitions"][preset_definition]["enum"],
        json!(["studio", "three_point", "product", "overcast"])
    );
}

#[test]
fn light_preset_command_is_atomic_undoable_saved_and_replayable() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Preset cube".into(),
            size: 2.0,
        })
        .unwrap();
    let mut custom = settings();
    custom.camera.position = [9.0, -8.0, 7.0];
    custom.width = 48;
    custom.height = 32;
    custom.samples = 3;
    custom.max_bounces = 1;
    custom.seed = 11;
    scene
        .execute(Command::SetRenderSettings { settings: custom })
        .unwrap();
    let before = scene.render_settings.clone();
    let before_value = serde_json::to_value(&scene).unwrap();
    let before_journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let before_object = serde_json::to_value(scene.object(ObjectId(1)).unwrap()).unwrap();
    let dry_run = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![Command::ApplyLightPreset {
                preset: LightPreset::Overcast,
            }],
            true,
        )
        .unwrap();
    assert!(dry_run.dry_run);
    assert!(dry_run.changed_ids.is_empty());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before_value);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        before_journal
    );
    let mut invalid = before.clone();
    invalid.width = 0;
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::ApplyLightPreset {
                    preset: LightPreset::Studio,
                },
                Command::SetRenderSettings { settings: invalid },
            ],
            false,
        )
        .is_err());
    assert_eq!(serde_json::to_value(&scene).unwrap(), before_value);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        before_journal
    );
    let execution = scene
        .execute(Command::ApplyLightPreset {
            preset: LightPreset::Product,
        })
        .unwrap();
    assert!(execution.changed_ids.is_empty());
    assert_eq!(
        serde_json::to_value(&execution.results).unwrap(),
        json!([{"result":"Changed", "data":{"ids":[]}}])
    );
    assert_eq!(
        serde_json::to_value(scene.object(ObjectId(1)).unwrap()).unwrap(),
        before_object
    );
    assert_eq!(scene.render_settings.camera, before.camera);
    assert_eq!(scene.render_settings.width, before.width);
    assert_eq!(scene.render_settings.height, before.height);
    assert_eq!(scene.render_settings.samples, before.samples);
    assert_eq!(scene.render_settings.max_bounces, before.max_bounces);
    assert_eq!(scene.render_settings.seed, before.seed);
    let preset = scene.render_settings.clone();
    scene.undo().unwrap();
    assert_eq!(scene.render_settings, before);
    scene.redo().unwrap();
    assert_eq!(scene.render_settings, preset);

    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("preset.ezee");
    scene.save_as(&project).unwrap();
    let reopened = Scene::open(&project).unwrap();
    assert_eq!(reopened.render_settings, preset);
    assert_eq!(reopened.schema_version, 22);
    let log = scene.command_log_file().unwrap();
    let log: ezee_core::CommandLogFile =
        serde_json::from_slice(&serde_json::to_vec(&log).unwrap()).unwrap();
    let replayed = log.replay().unwrap();
    assert_eq!(replayed.render_settings, preset);
    assert_eq!(
        serde_json::to_value(&replayed).unwrap(),
        serde_json::to_value(&scene).unwrap()
    );
}

#[test]
fn light_presets_produce_distinct_repeatable_renders_and_preserve_all_gltf_lights() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Preset render".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::SetRenderSettings {
            settings: RenderSettings {
                width: 24,
                height: 16,
                samples: 1,
                max_bounces: 1,
                seed: 17,
                ..RenderSettings::default()
            },
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut digests = std::collections::BTreeSet::new();
    for preset in [
        LightPreset::Studio,
        LightPreset::ThreePoint,
        LightPreset::Product,
        LightPreset::Overcast,
    ] {
        scene.execute(Command::ApplyLightPreset { preset }).unwrap();
        let first = scene.render().unwrap();
        assert_eq!(first.digest, scene.render().unwrap().digest);
        assert!(digests.insert(first.digest));
        let name = serde_json::to_value(preset).unwrap();
        let path = dir.path().join(format!("{}.gltf", name.as_str().unwrap()));
        let before = serde_json::to_value(&scene).unwrap();
        let report = scene.export_gltf(&path).unwrap();
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(report.light_count, scene.render_settings.lights.len());
        let root: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let exported = root["extensions"]["KHR_lights_punctual"]["lights"]
            .as_array()
            .unwrap();
        for (index, light) in scene.render_settings.lights.iter().enumerate() {
            assert_eq!(exported[index]["name"], light.name);
            assert_eq!(exported[index]["type"], "point");
            assert_eq!(exported[index]["color"], json!(light.color));
            assert_eq!(exported[index]["intensity"], json!(light.intensity));
            let nodes: Vec<_> = root["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|node| {
                    node.pointer("/extensions/KHR_lights_punctual/light") == Some(&json!(index))
                })
                .collect();
            assert_eq!(nodes.len(), 1);
            assert_eq!(nodes[0]["name"], light.name);
            assert_eq!(nodes[0]["translation"], json!(light.position));
        }
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    }
}

#[test]
fn asynchronous_render_jobs_report_progress_results_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let scene = fixture();
    let jobs = ezee_core::RenderJobManager::default();
    let mut small = settings();
    small.width = 24;
    small.height = 16;
    small.samples = 1;
    small.max_bounces = 0;
    let still_path = dir.path().join("async.png");
    let still = jobs
        .start_still(
            scene.clone(),
            small.clone(),
            0.0,
            still_path.to_string_lossy().into_owned(),
            false,
        )
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let done = loop {
        let status = jobs.status(still).unwrap();
        if matches!(
            status.state,
            ezee_core::RenderJobState::Completed
                | ezee_core::RenderJobState::Failed
                | ezee_core::RenderJobState::Cancelled
        ) {
            break status;
        }
        assert!(std::time::Instant::now() < deadline, "render job timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(matches!(done.state, ezee_core::RenderJobState::Completed));
    assert_eq!(done.progress, 1.0);
    assert!(done.result.is_some());
    assert!(still_path.is_file());

    let cancel = jobs
        .start_still(
            scene,
            ezee_core::RenderSettings {
                width: 1024,
                height: 1024,
                samples: 1,
                max_bounces: 0,
                ..small
            },
            0.0,
            dir.path().join("cancel.png").to_string_lossy().into_owned(),
            false,
        )
        .unwrap();
    jobs.cancel(cancel).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let cancelled = loop {
        let status = jobs.status(cancel).unwrap();
        if matches!(
            status.state,
            ezee_core::RenderJobState::Completed
                | ezee_core::RenderJobState::Failed
                | ezee_core::RenderJobState::Cancelled
        ) {
            break status;
        }
        assert!(std::time::Instant::now() < deadline, "cancel job timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(matches!(
        cancelled.state,
        ezee_core::RenderJobState::Cancelled
    ));
    assert_eq!(cancelled.error.unwrap().code, "render_cancelled");
}

#[test]
fn render_job_subscription_emits_state_and_terminal_progress_events() {
    let dir = tempfile::tempdir().unwrap();
    let scene = fixture();
    let jobs = ezee_core::RenderJobManager::default();
    let events = jobs.subscribe();
    let mut small = settings();
    small.width = 32;
    small.height = 24;
    small.samples = 1;
    small.max_bounces = 0;
    let job = jobs
        .start_still(
            scene,
            small,
            0.0,
            dir.path()
                .join("subscribed.png")
                .to_string_lossy()
                .into_owned(),
            false,
        )
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut statuses = Vec::new();
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(event) if event.status.job_id == job => {
                let terminal = matches!(
                    event.status.state,
                    ezee_core::RenderJobState::Completed
                        | ezee_core::RenderJobState::Failed
                        | ezee_core::RenderJobState::Cancelled
                );
                statuses.push(event.status);
                if terminal {
                    break;
                }
            }
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(error) => panic!("render event stream ended: {error}"),
        }
    }
    assert!(
        !statuses.is_empty(),
        "subscription did not emit a job event"
    );
    assert!(statuses.iter().any(|status| {
        matches!(
            status.state,
            ezee_core::RenderJobState::Completed
                | ezee_core::RenderJobState::Failed
                | ezee_core::RenderJobState::Cancelled
        )
    }));
    let final_status = statuses.last().unwrap();
    assert!(matches!(
        final_status.state,
        ezee_core::RenderJobState::Completed
    ));
    assert_eq!(final_status.progress, 1.0);
}
