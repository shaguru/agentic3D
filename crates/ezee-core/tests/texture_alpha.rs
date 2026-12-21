use ezee_core::{
    Command, FaceUv, Material, MaterialBlendMode, ObjectId, PointLight, RenderCamera,
    RenderControl, RenderProjection, RenderSettings, Scene, TextureColorSpace, TextureRef,
    Transform,
};

fn alpha_map(path: &std::path::Path) {
    let image = image::RgbaImage::from_fn(8, 4, |x, _| {
        image::Rgba([128, 128, 128, if x < 4 { 0 } else { 255 }])
    });
    image.save(path).unwrap();
}

fn plane(
    scene: &mut Scene,
    name: &str,
    width: f32,
    translation: [f32; 3],
    material: Material,
) -> ObjectId {
    scene
        .execute(Command::CreatePlane {
            name: name.into(),
            width,
            length: width,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    let id = scene.selection().active_object.unwrap();
    let mesh = &scene.object(id).unwrap().mesh;
    let faces = mesh
        .faces
        .iter()
        .map(|face| FaceUv {
            face_id: face.id,
            corners: face
                .vertices
                .iter()
                .map(|id| {
                    let p = mesh.vertices.iter().find(|v| v.id == *id).unwrap().position;
                    [p[0] / width + 0.5, p[1] / width + 0.5]
                })
                .collect(),
        })
        .collect();
    scene
        .execute(Command::UvSet {
            object_id: id,
            faces,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: id,
            transform: Transform {
                translation,
                ..Default::default()
            },
        })
        .unwrap();
    let name = material.name.clone();
    scene.execute(Command::CreateMaterial { material }).unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: id,
            material: name,
        })
        .unwrap();
    id
}

fn material(mode: MaterialBlendMode, opacity: f32, transmission: f32, path: &str) -> Material {
    Material {
        name: "Masked".into(),
        base_color: [0.0, 0.0, 0.0, opacity],
        emission_color: [1.0, 0.0, 0.0],
        emission_strength: 1.0,
        blend_mode: mode,
        transmission,
        base_color_texture: Some(TextureRef {
            path: path.into(),
            color_space: TextureColorSpace::Srgb,
        }),
        ..Default::default()
    }
}

fn settings() -> RenderSettings {
    RenderSettings {
        camera: RenderCamera {
            position: [0.0, 0.0, 6.0],
            target: [0.0; 3],
            up: [0.0, 1.0, 0.0],
            fov_degrees: 45.0,
            ..RenderCamera::default()
        },
        width: 64,
        height: 64,
        samples: 1,
        max_bounces: 0,
        environment: [0.0, 0.0, 0.25],
        lights: Vec::new(),
        ..Default::default()
    }
}

fn render(scene: &Scene, settings: &RenderSettings) -> ezee_core::RenderImage {
    ezee_core::render_with_projection_at(
        scene,
        settings,
        0.0,
        &RenderControl::default(),
        RenderProjection::Orthographic { vertical_span: 4.0 },
    )
    .unwrap()
}

fn pixel(image: &ezee_core::RenderImage, x: usize, y: usize) -> [u8; 3] {
    let offset = (y * image.width as usize + x) * 4;
    image.pixels[offset..offset + 3].try_into().unwrap()
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        text.push(TABLE[(a >> 2) as usize] as char);
        text.push(TABLE[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        text.push(if chunk.len() > 1 {
            TABLE[(((b & 15) << 2) | (c >> 6)) as usize] as char
        } else {
            '='
        });
        text.push(if chunk.len() > 2 {
            TABLE[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    text
}

#[test]
fn managed_png_alpha_survives_save_reopen_without_external_assets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mask.png");
    alpha_map(&path);
    let mut scene = Scene::default();
    plane(
        &mut scene,
        "Managed alpha",
        2.0,
        [0.0; 3],
        material(MaterialBlendMode::AlphaMask, 1.0, 0.0, "mask.png"),
    );
    scene.save_as(dir.path().join("external.ezee")).unwrap();
    let external = render(&scene, &settings());
    let managed: ezee_core::ManagedImage = serde_json::from_value(
        serde_json::json!({ "png_base64": base64(&std::fs::read(&path).unwrap()) }),
    )
    .unwrap();
    let key = managed.key();
    let mut document = serde_json::to_value(&scene).unwrap();
    document["contents"]["materials"]["Masked"]["base_color_texture"]["path"] =
        serde_json::json!(&key);
    document["contents"]["managed_images"] = serde_json::json!({ key: managed });
    let scene: Scene = serde_json::from_value(document).unwrap();
    scene.validate().unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(render(&scene, &settings()).pixels, external.pixels);
    let saved = dir.path().join("managed.ezee");
    scene.save(&saved).unwrap();
    let reopened = Scene::open(saved).unwrap();
    assert_eq!(reopened.digest().unwrap(), scene.digest().unwrap());
    assert_eq!(render(&reopened, &settings()).pixels, external.pixels);
    let assets = reopened.load_assets();
    let image = assets.images.values().next().unwrap();
    assert_eq!(image.sample([0.25, 0.5])[3], 0.0);
    assert_eq!(image.sample([0.75, 0.5])[3], 1.0);
}

#[test]
fn texture_alpha_visibility_respects_mask_factor_opaque_blend_and_missing_fallback() {
    let dir = tempfile::tempdir().unwrap();
    alpha_map(&dir.path().join("mask.png"));
    let mut scene = Scene::default();
    let id = plane(
        &mut scene,
        "Coverage",
        2.0,
        [0.0; 3],
        material(MaterialBlendMode::AlphaMask, 1.0, 0.0, "mask.png"),
    );
    scene.save_as(dir.path().join("alpha.ezee")).unwrap();
    let settings = settings();
    let background = render(&Scene::default(), &settings);
    let masked = render(&scene, &settings);
    let left = pixel(&masked, 23, 28);
    let right = pixel(&masked, 41, 28);
    assert_eq!(left, pixel(&background, 23, 28));
    assert!(
        right[0] > 100 && right[2] == 0,
        "opaque texel remains visible: {right:?}"
    );
    assert_eq!(masked.pixels, render(&scene, &settings).pixels);
    for (mode, factor, transmission) in [
        (MaterialBlendMode::AlphaMask, 0.49, 0.0),
        (MaterialBlendMode::Opaque, 0.0, 1.0),
        (MaterialBlendMode::Blend, 0.5, 0.5),
        (MaterialBlendMode::Blend, 1.0, 1.0),
    ] {
        scene
            .execute(Command::SetMaterial {
                name: "Masked".into(),
                material: material(mode, factor, transmission, "mask.png"),
            })
            .unwrap();
        let image = render(&scene, &settings);
        let a = pixel(&image, 23, 28);
        let b = pixel(&image, 41, 28);
        match mode {
            MaterialBlendMode::AlphaMask => assert_eq!(image.pixels, background.pixels),
            MaterialBlendMode::Opaque => {
                assert_eq!(a, right);
                assert_eq!(b, right);
            }
            MaterialBlendMode::Blend if transmission == 1.0 => {
                assert_eq!(image.pixels, background.pixels)
            }
            MaterialBlendMode::Blend => {
                assert_eq!(a, left);
                assert!(b[0] > 0 && b[2] > 0 && b[0] < right[0]);
            }
        }
    }
    scene
        .execute(Command::SetMaterial {
            name: "Masked".into(),
            material: material(MaterialBlendMode::AlphaMask, 1.0, 0.0, "missing.png"),
        })
        .unwrap();
    assert_eq!(
        pixel(&render(&scene, &settings), 23, 28),
        right,
        "missing texture alpha defaults to one"
    );
    scene
        .execute(Command::SetMaterial {
            name: "Masked".into(),
            material: material(MaterialBlendMode::AlphaMask, 1.0, 0.0, "mask.png"),
        })
        .unwrap();
    scene.execute(Command::UvClear { object_id: id }).unwrap();
    assert_eq!(
        pixel(&render(&scene, &settings), 23, 28),
        right,
        "unmapped texture alpha defaults to one"
    );
}

#[test]
fn texture_alpha_punches_real_cpu_shadow_holes_and_blend_attenuates() {
    let dir = tempfile::tempdir().unwrap();
    alpha_map(&dir.path().join("mask.png"));
    let mut scene = Scene::default();
    plane(
        &mut scene,
        "Receiver",
        4.0,
        [0.0; 3],
        Material {
            name: "Receiver".into(),
            base_color: [0.5, 0.5, 0.5, 1.0],
            ..Default::default()
        },
    );
    let blocker = plane(
        &mut scene,
        "Off-camera blocker",
        2.0,
        [2.0, 0.0, 2.0],
        material(MaterialBlendMode::AlphaMask, 1.0, 0.0, "mask.png"),
    );
    scene.save_as(dir.path().join("shadow.ezee")).unwrap();
    let mut settings = settings();
    settings.environment = [0.0; 3];
    settings.lights = vec![PointLight {
        position: [4.0, 0.0, 4.0],
        intensity: 100.0,
        ..Default::default()
    }];
    let masked = render(&scene, &settings);
    let hole = pixel(&masked, 23, 28);
    let blocked = pixel(&masked, 41, 28);
    assert!(
        hole[0] > 20,
        "transparent texel admits direct light: {hole:?}"
    );
    assert_eq!(blocked, [0; 3], "opaque texel casts a shadow");
    scene
        .execute(Command::Hide {
            object_id: blocker,
            hidden: true,
        })
        .unwrap();
    let lit = render(&scene, &settings);
    assert_eq!(pixel(&lit, 23, 28), hole);
    assert!(pixel(&lit, 41, 28)[0] > 20);
    scene
        .execute(Command::Hide {
            object_id: blocker,
            hidden: false,
        })
        .unwrap();
    scene
        .execute(Command::SetMaterial {
            name: "Masked".into(),
            material: material(MaterialBlendMode::Blend, 0.5, 0.5, "mask.png"),
        })
        .unwrap();
    let blended = render(&scene, &settings);
    assert_eq!(pixel(&blended, 23, 28), hole);
    let attenuated = pixel(&blended, 41, 28)[0];
    assert!(attenuated > 0 && attenuated < pixel(&lit, 41, 28)[0]);
    scene
        .execute(Command::SetMaterial {
            name: "Masked".into(),
            material: material(MaterialBlendMode::Opaque, 0.0, 1.0, "mask.png"),
        })
        .unwrap();
    assert_eq!(pixel(&render(&scene, &settings), 23, 28), [0; 3]);
}
