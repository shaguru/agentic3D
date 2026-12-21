use ezee_core::{
    Command, EzeeError, LightPreset, Material, ObjectId, PointLight, RenderCamera, RenderControl,
    RenderFrameMetadata, RenderProjection, RenderSettings, Scene,
};
use serde_json::json;
use std::sync::atomic::Ordering;

fn legacy_settings() -> RenderSettings {
    RenderSettings {
        camera: RenderCamera {
            position: [4.0, -5.0, 3.0],
            target: [0.0; 3],
            up: [0.0, 0.0, 1.0],
            fov_degrees: 50.0,
            ..Default::default()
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

#[test]
fn depth_of_field_zero_aperture_retains_pre_lens_pinhole_pixels_and_rng() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Pinhole compatibility".into(),
            size: 2.0,
        })
        .unwrap();
    let mut settings = legacy_settings();
    let image = ezee_core::render_scene(&scene, &settings).unwrap();
    // Captured from the schema-21 release executable before the lens code was
    // changed. Evidence records its executable SHA-256 and full settings.
    assert_eq!(
        image.digest,
        "9f9d242e80df19ab40a0389d333c8e3fd7fe99993113f5df75ed4fc96a88584e"
    );
    settings.camera.focus_distance = 0.0001;
    assert_eq!(
        ezee_core::render_scene(&scene, &settings).unwrap().pixels,
        image.pixels
    );
    settings.camera.focus_distance = 100_000_000.0;
    assert_eq!(
        ezee_core::render_scene(&scene, &settings).unwrap().pixels,
        image.pixels
    );
    let legacy = json!({"position":[4.0,-5.0,3.0],"target":[0.0,0.0,0.0],"up":[0.0,0.0,1.0],"fov_degrees":50.0});
    let camera: RenderCamera = serde_json::from_value(legacy).unwrap();
    assert_eq!(camera.aperture_radius, 0.0);
    assert_eq!(camera.focus_distance, 10.0);
    assert_eq!(camera, legacy_settings().camera);
}

fn checker() -> (Scene, RenderSettings) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Focal plane checker".into(),
            width: 6.0,
            length: 6.0,
            segments_x: 8,
            segments_y: 8,
        })
        .unwrap();
    for (slot, (name, strength)) in [("White", 1.0), ("Black", 0.0)].into_iter().enumerate() {
        scene
            .execute(Command::CreateMaterial {
                material: Material {
                    name: name.into(),
                    base_color: [0.0, 0.0, 0.0, 1.0],
                    emission_color: [1.0; 3],
                    emission_strength: strength,
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(1),
                material: name.into(),
            })
            .unwrap();
        let faces = scene
            .object(ObjectId(1))
            .unwrap()
            .mesh
            .faces
            .iter()
            .enumerate()
            .filter(|(index, _)| ((index % 8) + (index / 8)) % 2 == usize::from(strength == 0.0))
            .map(|(_, face)| face.id)
            .collect();
        scene
            .execute(Command::AssignFaceMaterial {
                object_id: ObjectId(1),
                face_ids: faces,
                slot: slot as u32,
            })
            .unwrap();
    }
    let settings = RenderSettings {
        camera: RenderCamera {
            position: [0.0, 0.0, 6.0],
            target: [0.0; 3],
            up: [0.0, 1.0, 0.0],
            focus_distance: 6.0,
            ..Default::default()
        },
        width: 64,
        height: 48,
        samples: 64,
        max_bounces: 0,
        lights: Vec::new(),
        environment: [0.0; 3],
        seed: 983,
    };
    (scene, settings)
}

fn total_difference(a: &[u8], b: &[u8]) -> u64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum()
}

#[test]
fn depth_of_field_focal_checker_stays_sharp_while_other_planes_blur_deterministically() {
    let (scene, mut settings) = checker();
    let before = scene.summary().unwrap();
    let sharp = ezee_core::render_scene(&scene, &settings).unwrap();
    settings.camera.aperture_radius = 0.7;
    let focused = ezee_core::render_scene(&scene, &settings).unwrap();
    assert!(
        total_difference(&focused.pixels, &sharp.pixels) <= 6,
        "rays on the focal plane retain checker geometry independently of aperture"
    );
    settings.camera.focus_distance = 3.0;
    let blurred = ezee_core::render_scene(&scene, &settings).unwrap();
    assert!(
        total_difference(&blurred.pixels, &sharp.pixels) > 20_000,
        "out-of-focus checker needs visible spatial blur"
    );
    assert_eq!(
        blurred.pixels,
        ezee_core::render_scene(&scene, &settings).unwrap().pixels
    );
    settings.seed += 1;
    assert_ne!(
        blurred.digest,
        ezee_core::render_scene(&scene, &settings).unwrap().digest
    );
    assert_eq!(scene.summary().unwrap(), before);
}

#[test]
fn depth_of_field_orthographic_override_preserves_per_pixel_focus_plane() {
    let (scene, mut settings) = checker();
    let projection = RenderProjection::Orthographic { vertical_span: 5.0 };
    let render = |settings: &RenderSettings| {
        ezee_core::render_with_projection_at(
            &scene,
            settings,
            0.0,
            &RenderControl::default(),
            projection,
        )
        .unwrap()
    };
    let sharp = render(&settings);
    settings.camera.aperture_radius = 0.7;
    let focused = render(&settings);
    assert!(total_difference(&sharp.pixels, &focused.pixels) <= 6);
    settings.camera.focus_distance = 12.0;
    assert!(total_difference(&sharp.pixels, &render(&settings).pixels) > 10_000);
}

#[test]
fn depth_of_field_validation_commands_history_metadata_and_presets_preserve_lens_contract() {
    let (mut scene, mut settings) = checker();
    settings.camera.aperture_radius = 0.4;
    settings.camera.focus_distance = 7.5;
    for preset in [
        LightPreset::Studio,
        LightPreset::ThreePoint,
        LightPreset::Product,
        LightPreset::Overcast,
    ] {
        let camera = settings.camera.clone();
        settings.apply_light_preset(preset).unwrap();
        assert_eq!(settings.camera, camera);
    }
    let before = scene.summary().unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    for (aperture, focus) in [
        (-0.01, 1.0),
        (f32::NAN, 1.0),
        (f32::INFINITY, 1.0),
        (1_000_001.0, 1.0),
        (0.0, 0.0),
        (0.0, f32::NAN),
        (0.0, f32::INFINITY),
        (0.0, 100_000_100.0),
    ] {
        let mut invalid = settings.clone();
        invalid.camera.aperture_radius = aperture;
        invalid.camera.focus_distance = focus;
        assert!(
            invalid.validate().is_err(),
            "invalid lens {aperture:?}/{focus:?}"
        );
        assert!(scene
            .execute(Command::SetRenderSettings { settings: invalid })
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }
    scene
        .execute(Command::SetRenderSettings {
            settings: settings.clone(),
        })
        .unwrap();
    let committed = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), committed);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("lens.ezee");
    scene.save(&path).unwrap();
    assert_eq!(
        Scene::open(path).unwrap().render_settings.camera,
        settings.camera
    );
    assert_eq!(
        scene
            .command_log_file()
            .unwrap()
            .replay()
            .unwrap()
            .render_settings
            .camera,
        settings.camera
    );
    let image = ezee_core::render_scene(&scene, &settings).unwrap();
    let metadata = RenderFrameMetadata::from_image(&scene, &settings, 0.0, &image, None);
    assert_eq!(metadata.camera, settings.camera);
    assert_eq!(
        serde_json::to_value(&metadata).unwrap()["camera"]["aperture_radius"],
        json!(settings.camera.aperture_radius)
    );
    let control = RenderControl::default();
    control.cancelled.store(true, Ordering::Relaxed);
    assert!(matches!(
        ezee_core::render_with_control(&scene, &settings, &control),
        Err(EzeeError::RenderCancelled)
    ));
    assert_eq!(control.completed_rows.load(Ordering::Relaxed), 0);
    let mut artistic = settings.clone();
    artistic.camera.aperture_radius = 1_000_000.0;
    artistic.camera.focus_distance = 0.0001;
    artistic.width = 1;
    artistic.height = 1;
    artistic.samples = 1;
    artistic.validate().unwrap();
    ezee_core::render_scene(&scene, &artistic).unwrap();
}

#[test]
fn depth_of_field_schema_twenty_one_migrates_to_pinhole_without_rewriting_source() {
    let (mut scene, mut settings) = checker();
    settings.camera.aperture_radius = 0.4;
    settings.camera.focus_distance = 7.5;
    scene
        .execute(Command::SetRenderSettings {
            settings: settings.clone(),
        })
        .unwrap();
    let mut legacy = serde_json::to_value(&scene).unwrap();
    legacy["schema_version"] = json!(21);
    let camera = legacy["render_settings"]["camera"].as_object_mut().unwrap();
    camera.remove("aperture_radius");
    camera.remove("focus_distance");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("legacy-pinhole.ezee");
    let bytes = serde_json::to_vec_pretty(&legacy).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let migrated = Scene::open(&path).unwrap();
    assert_eq!(migrated.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(migrated.render_settings.camera.aperture_radius, 0.0);
    assert_eq!(migrated.render_settings.camera.focus_distance, 10.0);
    assert_eq!(
        migrated.render_settings.camera.position,
        settings.camera.position
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let lens_path = directory.path().join("lens-schema22.ezee");
    scene.save(&lens_path).unwrap();
    let reopened = Scene::open(&lens_path).unwrap();
    assert_eq!(reopened.schema_version, ezee_core::CURRENT_SCHEMA_VERSION);
    assert_eq!(reopened.render_settings, settings);
}
