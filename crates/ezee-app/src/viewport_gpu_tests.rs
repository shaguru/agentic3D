//! Opt-in pixel checks through the production viewport pipeline, without UI input.
use super::*;
use ezee_core::{Command, Material, MaterialBlendMode, PointLight, RenderCamera, RenderSettings};
use std::{
    future::Future,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
};

fn block_on<T>(future: impl Future<Output = T>) -> T {
    struct Signal(std::thread::Thread);
    impl Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Signal(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park(),
        }
    }
}

pub(super) fn viewport() -> Viewport {
    let config = egui_wgpu::WgpuConfiguration::default();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let state = block_on(egui_wgpu::RenderState::create(
        &config, &instance, None, None, 1, false,
    ))
    .expect("GPU parity tests need a working wgpu adapter");
    eprintln!("Pixel regression GPU: {:?}", state.adapter.get_info());
    Viewport::new(state)
}

fn pixels(viewport: &mut Viewport, scene: &Scene, camera: &Camera) -> Vec<u8> {
    pixels_with_preview(viewport, scene, camera, None, false)
}

fn pixels_with_preview(
    viewport: &mut Viewport,
    scene: &Scene,
    camera: &Camera,
    preview: Preview<'_>,
    source_cage: bool,
) -> Vec<u8> {
    let [width, height] = [128, 128];
    viewport
        .render(scene, camera, [width, height], preview, source_cage)
        .unwrap();
    let device = &viewport.state.device;
    let row_bytes = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("viewport pixel regression"),
        size: u64::from(row_bytes * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        viewport.color.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: None,
            },
        },
        viewport.color.size(),
    );
    viewport.state.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).unwrap();
        });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let result = buffer
        .slice(..)
        .get_mapped_range()
        .chunks(row_bytes as usize)
        .flat_map(|row| row[..(width * 4) as usize].iter().copied())
        .collect();
    buffer.unmap();
    result
}

fn fixture() -> (Scene, Camera) {
    let camera = Camera {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: std::f32::consts::FRAC_PI_2,
        distance: 5.0,
        orthographic: false,
        ..Camera::default()
    };
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Parity cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Parity".into(),
                base_color: [0.3, 0.4, 0.5, 1.0],
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Parity".into(),
        })
        .unwrap();
    scene.execute(Command::ClearSelection).unwrap();
    scene
        .execute(Command::SetRenderSettings {
            settings: RenderSettings {
                camera: RenderCamera {
                    position: camera.eye().to_array(),
                    target: camera.target.to_array(),
                    up: camera.view_up().to_array(),
                    fov_degrees: 45.0,
                    ..RenderCamera::default()
                },
                environment: [0.0; 3],
                lights: vec![],
                width: 128,
                height: 128,
                samples: 16,
                max_bounces: 0,
                ..Default::default()
            },
        })
        .unwrap();
    (scene, camera)
}

fn sample(image: &[u8]) -> [u8; 3] {
    // Interior of the top face, away from the wire overlay and outer silhouette.
    let offset = (58 * 128 + 70) * 4;
    image[offset..offset + 3].try_into().unwrap()
}

/// Read production GPU pixels from the same unselected triangle in both modes.
/// A material edit must be visible in Material preview and invisible in Solid.
#[test]
#[ignore = "requires a native GPU"]
fn gpu_display_modes_draw_the_colored_triangle_and_lit_cube() {
    let mut viewport = viewport();
    let (mut cube, camera) = fixture();
    let unlit = sample(&pixels(&mut viewport, &cube, &camera));
    set_lights(
        &mut cube,
        vec![PointLight {
            position: [0.0, 0.0, 5.0],
            color: [1.0; 3],
            intensity: 40.0,
            ..Default::default()
        }],
    );
    let lit = sample(&pixels(&mut viewport, &cube, &camera));
    assert!(lit.iter().zip(unlit).all(|(on, off)| *on > off));

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("triangle.obj");
    std::fs::write(&path, "v -1.7 -1.3 0\nv 1.7 -1.3 0\nv 0 1.7 0\nf 1 2 3\n").unwrap();
    let (mut triangle, _) = Scene::from_obj(path).unwrap();
    triangle
        .execute(Command::SetRenderSettings {
            settings: cube.render_settings.clone(),
        })
        .unwrap();
    let paint = |color| Material {
        name: "Paint".into(),
        base_color: color,
        ..Default::default()
    };
    triangle
        .execute(Command::CreateMaterial {
            material: paint([0.9, 0.02, 0.02, 1.0]),
        })
        .unwrap();
    triangle
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Paint".into(),
        })
        .unwrap();
    triangle.execute(Command::ClearSelection).unwrap();
    let red = sample(&pixels(&mut viewport, &triangle, &camera));
    assert!(red[0].saturating_sub(red[2]) > 30, "red triangle: {red:?}");
    viewport.display_mode = ViewportDisplayMode::Solid;
    let clay = sample(&pixels(&mut viewport, &triangle, &camera));
    assert!(
        clay.iter().all(|v| *v > 20) && clay != red,
        "clay: {clay:?}"
    );
    triangle
        .execute(Command::SetMaterial {
            name: "Paint".into(),
            material: paint([0.02, 0.02, 0.9, 1.0]),
        })
        .unwrap();
    assert_eq!(clay, sample(&pixels(&mut viewport, &triangle, &camera)));
    viewport.display_mode = ViewportDisplayMode::MaterialPreview;
    let blue = sample(&pixels(&mut viewport, &triangle, &camera));
    assert!(
        blue[2].saturating_sub(blue[0]) > 30,
        "blue triangle: {blue:?}"
    );
    eprintln!("cube unlit/lit={unlit:?}/{lit:?}; triangle material red/blue={red:?}/{blue:?}; solid={clay:?}");
}

fn set_lights(scene: &mut Scene, lights: Vec<PointLight>) {
    let mut settings = scene.render_settings.clone();
    settings.lights = lights;
    scene
        .execute(Command::SetRenderSettings { settings })
        .unwrap();
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_multi_light -- --ignored --nocapture"]
fn gpu_multi_light_pixels_track_add_remove_reorder_and_the_last_supported_light() {
    let mut viewport = viewport();
    let (mut scene, camera) = fixture();
    assert_eq!(sample(&pixels(&mut viewport, &scene, &camera)), [0; 3]);
    let red = PointLight {
        name: "Red key".into(),
        position: [-2.0, 0.0, 5.0],
        color: [1.0, 0.0, 0.0],
        intensity: 30.0,
    };
    let blue = PointLight {
        name: "Blue fill".into(),
        position: [2.0, 0.0, 5.0],
        color: [0.0, 0.0, 1.0],
        intensity: 30.0,
    };
    set_lights(&mut scene, vec![red.clone()]);
    let red_only = sample(&pixels(&mut viewport, &scene, &camera));
    assert!(red_only[0] > 10 && red_only[1] == 0 && red_only[2] == 0);
    set_lights(&mut scene, vec![red.clone(), blue.clone()]);
    let both = pixels(&mut viewport, &scene, &camera);
    assert!(
        sample(&both)[2] > 10,
        "the second light must reach the shader"
    );
    assert_eq!(sample(&both)[0], red_only[0]);
    set_lights(&mut scene, vec![blue, red.clone()]);
    assert_eq!(pixels(&mut viewport, &scene, &camera), both);
    set_lights(&mut scene, vec![red.clone()]);
    assert_eq!(sample(&pixels(&mut viewport, &scene, &camera)), red_only);

    let mut lights: Vec<_> = (0..ezee_core::MAX_POINT_LIGHTS)
        .map(|i| PointLight {
            name: format!("Light {i}"),
            intensity: 0.0,
            ..red.clone()
        })
        .collect();
    let last = lights.last_mut().unwrap();
    last.intensity = 30.0;
    last.color = [0.0, 1.0, 0.0];
    set_lights(&mut scene, lights);
    let last = sample(&pixels(&mut viewport, &scene, &camera));
    assert!(
        last[0] == 0 && last[1] > 10 && last[2] == 0,
        "light 32: {last:?}"
    );
    set_lights(&mut scene, vec![]);
    assert_eq!(sample(&pixels(&mut viewport, &scene, &camera)), [0; 3]);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_direct -- --ignored --nocapture"]
fn gpu_direct_material_response_matches_cpu_for_multi_light_unoccluded_surfaces() {
    let mut viewport = viewport();
    let (mut scene, camera) = fixture();
    set_lights(
        &mut scene,
        vec![
            PointLight {
                position: [-2.0, -1.0, 5.0],
                color: [1.0, 0.2, 0.05],
                intensity: 30.0,
                ..Default::default()
            },
            PointLight {
                name: "Fill".into(),
                position: [2.0, 1.0, 5.0],
                color: [0.05, 0.3, 1.0],
                intensity: 30.0,
            },
        ],
    );
    for (metallic, roughness) in [(0.0, 0.2), (0.0, 0.8), (0.8, 0.2), (1.0, 0.8)] {
        scene
            .execute(Command::SetMaterial {
                name: "Parity".into(),
                material: Material {
                    name: "Parity".into(),
                    base_color: [0.3, 0.4, 0.5, 1.0],
                    metallic,
                    roughness,
                    ..Default::default()
                },
            })
            .unwrap();
        let gpu = sample(&pixels(&mut viewport, &scene, &camera));
        let cpu = sample(&scene.render().unwrap().pixels);
        eprintln!("metallic={metallic} roughness={roughness}: GPU {gpu:?}, CPU {cpu:?}");
        for i in 0..3 {
            assert!(gpu[i].abs_diff(cpu[i]) <= 3, "GPU {gpu:?}, CPU {cpu:?}");
        }
    }
}

fn shadow_fixture() -> (Scene, Camera) {
    let (mut scene, camera) = fixture();
    set_lights(
        &mut scene,
        vec![
            PointLight {
                name: "Red key".into(),
                position: [-2.0, 0.0, 5.0],
                color: [1.0, 0.0, 0.0],
                intensity: 30.0,
            },
            PointLight {
                name: "Blue fill".into(),
                position: [2.0, 0.0, 5.0],
                color: [0.0, 0.0, 1.0],
                intensity: 30.0,
            },
        ],
    );
    scene
        .execute(Command::CreateCube {
            name: "Occluder".into(),
            size: 0.7,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(2),
            transform: Transform {
                translation: [-0.9, 0.0, 3.0],
                ..Default::default()
            },
        })
        .unwrap();
    scene.execute(Command::ClearSelection).unwrap();
    (scene, camera)
}

fn assert_sample_matches_cpu(viewport: &mut Viewport, scene: &Scene, camera: &Camera) -> [u8; 3] {
    let gpu = sample(&pixels(viewport, scene, camera));
    let cpu = sample(&scene.render().unwrap().pixels);
    eprintln!("shadow pixel: GPU {gpu:?}, CPU {cpu:?}");
    for channel in 0..3 {
        assert!(
            gpu[channel].abs_diff(cpu[channel]) <= 3,
            "GPU {gpu:?}, CPU {cpu:?}"
        );
    }
    gpu
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_environment_ibl -- --ignored --nocapture"]
fn gpu_environment_ibl_responds_to_metallic_and_roughness_without_point_lights() {
    let mut viewport = viewport();
    let (mut scene, camera) = fixture();
    scene.render_settings.environment = [0.4, 0.5, 0.6];
    scene.render_settings.lights.clear();
    let material = |metallic, roughness| Material {
        name: "Parity".into(),
        base_color: [0.3, 0.4, 0.5, 1.0],
        metallic,
        roughness,
        ..Default::default()
    };
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(0.0, 0.2),
        })
        .unwrap();
    let diffuse = sample(&pixels(&mut viewport, &scene, &camera));
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(1.0, 0.2),
        })
        .unwrap();
    let polished_metal = sample(&pixels(&mut viewport, &scene, &camera));
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(1.0, 0.9),
        })
        .unwrap();
    let rough_metal = sample(&pixels(&mut viewport, &scene, &camera));
    assert!(diffuse.iter().any(|value| *value > 0));
    assert!(polished_metal.iter().any(|value| *value > 0));
    assert!(rough_metal.iter().any(|value| *value > 0));
    assert_ne!(
        diffuse, polished_metal,
        "metallic must change environment response"
    );
    assert_ne!(
        polished_metal, rough_metal,
        "roughness must change environment response"
    );
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_alpha_mask -- --ignored --nocapture"]
fn gpu_alpha_mask_matches_cpu_cutout_threshold() {
    let mut viewport = viewport();
    let (mut scene, camera) = fixture();
    let light = PointLight {
        position: [-2.0, 0.0, 5.0],
        intensity: 30.0,
        ..Default::default()
    };
    set_lights(&mut scene, vec![light.clone()]);
    let material = |opacity| Material {
        name: "Parity".into(),
        base_color: [0.3, 0.4, 0.5, opacity],
        ..Default::default()
    };
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(0.49),
        })
        .unwrap();
    let masked_gpu = sample(&pixels(&mut viewport, &scene, &camera));
    let masked_cpu = sample(&scene.render().unwrap().pixels);
    assert_eq!(masked_cpu, [0; 3]);

    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(0.5),
        })
        .unwrap();
    let opaque_gpu = sample(&pixels(&mut viewport, &scene, &camera));
    let opaque_cpu = sample(&scene.render().unwrap().pixels);
    eprintln!("alpha mask sample: masked GPU {masked_gpu:?}, opaque GPU {opaque_gpu:?}, opaque CPU {opaque_cpu:?}");
    assert_ne!(masked_gpu, opaque_gpu);
    assert_ne!(opaque_gpu, [0; 3]);
    assert_ne!(opaque_cpu, [0; 3]);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_blended_material_alpha -- --ignored --nocapture"]
fn gpu_blended_material_alpha_composites_over_clear_color() {
    let mut viewport = viewport();
    let (mut scene, camera) = fixture();
    scene.render_settings.lights.clear();
    scene.render_settings.environment = [0.3, 0.35, 0.4];
    let material = |mode, opacity| Material {
        name: "Parity".into(),
        base_color: [0.85, 0.1, 0.05, opacity],
        blend_mode: mode,
        ..Default::default()
    };
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(MaterialBlendMode::Blend, 0.5),
        })
        .unwrap();
    let blended = sample(&pixels(&mut viewport, &scene, &camera));
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: material(MaterialBlendMode::Opaque, 1.0),
        })
        .unwrap();
    let opaque = sample(&pixels(&mut viewport, &scene, &camera));
    eprintln!("blend sample: blended GPU {blended:?}, opaque GPU {opaque:?}");
    assert!(blended.iter().any(|value| *value > 0));
    assert_ne!(blended, opaque);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_blend_depth_order -- --ignored --nocapture"]
fn gpu_blend_depth_order_tracks_camera_and_ignores_object_creation_order() {
    fn layered_scene(red_first: bool) -> Scene {
        let mut scene = Scene::default();
        for (name, emission, z) in if red_first {
            [
                ("Red", [1.0, 0.0, 0.0], 0.5),
                ("Blue", [0.0, 0.0, 1.0], -0.5),
            ]
        } else {
            [
                ("Blue", [0.0, 0.0, 1.0], -0.5),
                ("Red", [1.0, 0.0, 0.0], 0.5),
            ]
        } {
            scene
                .execute(Command::CreatePlane {
                    name: name.into(),
                    width: 3.0,
                    length: 3.0,
                    segments_x: 1,
                    segments_y: 1,
                })
                .unwrap();
            let id = scene.selection().active_object.unwrap();
            scene
                .execute(Command::Transform {
                    object_id: id,
                    transform: ezee_core::Transform {
                        translation: [0.0, 0.0, z],
                        ..Default::default()
                    },
                })
                .unwrap();
            scene
                .execute(Command::CreateMaterial {
                    material: Material {
                        name: name.into(),
                        base_color: [0.0, 0.0, 0.0, 0.5],
                        emission_color: emission,
                        emission_strength: 1.0,
                        blend_mode: MaterialBlendMode::Blend,
                        ..Default::default()
                    },
                })
                .unwrap();
            scene
                .execute(Command::AssignMaterial {
                    object_id: id,
                    material: name.into(),
                })
                .unwrap();
        }
        scene.execute(Command::ClearSelection).unwrap();
        scene.render_settings.environment = [0.0; 3];
        scene.render_settings.lights.clear();
        scene
    }

    let mut viewport = viewport();
    let scene = layered_scene(true);
    let reversed = layered_scene(false);
    let camera = Camera {
        target: Vec3::ZERO,
        pitch: std::f32::consts::FRAC_PI_2,
        yaw: 0.0,
        distance: 5.0,
        ..Camera::default()
    };
    let top = sample(&pixels(&mut viewport, &scene, &camera));
    assert!(
        top[0] > top[2],
        "red front layer must dominate from above: {top:?}"
    );
    let warm_stats = viewport.meshes.stats;
    let bottom_camera = Camera {
        pitch: -camera.pitch,
        ..camera.clone()
    };
    let bottom = sample(&pixels(&mut viewport, &scene, &bottom_camera));
    assert!(
        bottom[2] > bottom[0],
        "blue front layer must dominate from below: {bottom:?}"
    );
    assert_eq!(
        viewport.meshes.stats, warm_stats,
        "camera-only sorting reuses geometry and uploads"
    );
    assert_eq!(sample(&pixels(&mut viewport, &reversed, &camera)), top);
    assert_eq!(
        sample(&pixels(&mut viewport, &reversed, &bottom_camera)),
        bottom
    );
    let mut attached = scene.clone();
    attached
        .execute(Command::AttachObjects {
            target_object_id: ObjectId(1),
            object_ids: vec![ObjectId(2)],
            bake_evaluated: false,
            evaluation_target: Default::default(),
        })
        .unwrap();
    attached.execute(Command::ClearSelection).unwrap();
    assert_eq!(sample(&pixels(&mut viewport, &attached, &camera)), top);
    assert_eq!(
        sample(&pixels(&mut viewport, &attached, &bottom_camera)),
        bottom,
        "one object's per-face materials use the same global triangle ordering"
    );
    eprintln!("depth-sorted blend sample: top {top:?}, bottom {bottom:?}; both object orders and attached face slots match");
}

fn texture_alpha_plane(
    scene: &mut Scene,
    name: &str,
    width: f32,
    position: [f32; 3],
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
        .map(|face| ezee_core::FaceUv {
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
                translation: position,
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

fn texture_alpha_material(mode: MaterialBlendMode, factor: f32, transmission: f32) -> Material {
    Material {
        name: "Alpha texture".into(),
        base_color: [0.4, 0.4, 0.4, factor],
        base_color_texture: Some(ezee_core::TextureRef {
            path: "alpha.png".into(),
            color_space: ezee_core::TextureColorSpace::Srgb,
        }),
        blend_mode: mode,
        transmission,
        ..Default::default()
    }
}

fn texture_alpha_camera() -> Camera {
    Camera {
        target: Vec3::ZERO,
        pitch: std::f32::consts::FRAC_PI_2,
        yaw: 0.0,
        distance: 2.0 / (45_f32.to_radians() * 0.5).tan(),
        orthographic: true,
        ..Default::default()
    }
}

fn texture_alpha_pixel(image: &[u8], x: usize) -> [u8; 3] {
    let offset = (55 * 128 + x) * 4;
    image[offset..offset + 3].try_into().unwrap()
}

fn diagnostic_pixel_counts(image: &[u8]) -> (usize, usize) {
    let cyan = image
        .chunks_exact(4)
        .filter(|p| p[0] < 40 && p[1] > 220 && p[2] > 240)
        .count();
    let magenta = image
        .chunks_exact(4)
        .filter(|p| p[0] > 240 && p[1] < 120 && p[2] > 210)
        .count();
    (cyan, magenta)
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_normal_diagnostics -- --ignored --nocapture"]
fn gpu_normal_diagnostics_visible_lines_cache_contexts_and_resource_rebuild() {
    let (mut scene, _) = fixture();
    let camera = Camera::default();
    let mut viewport = viewport();
    viewport.display_mode = ViewportDisplayMode::FaceOrientation;
    viewport.overlays = ViewportOverlays {
        grid: false,
        axes: false,
        floor: false,
    };
    let baseline = pixels(&mut viewport, &scene, &camera);
    assert_eq!(viewport.meshes.stats.normal_uploads, 0);
    viewport.normals = ViewportNormalDiagnostics {
        faces: true,
        corners: true,
        length: 0.7,
        xray: false,
    };
    let before = scene.summary().unwrap();
    let visible = pixels(&mut viewport, &scene, &camera);
    let (cyan, magenta) = diagnostic_pixel_counts(&visible);
    assert!(
        cyan > 3 && magenta > 3,
        "normal rays must reach real pixels: cyan={cyan}, magenta={magenta}"
    );
    assert_ne!(visible, baseline);
    assert!(viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("30 vectors"));
    assert_eq!(scene.summary().unwrap(), before);
    let cached = viewport.meshes.stats;
    let mut moved = camera.clone();
    moved.yaw += 0.2;
    pixels(&mut viewport, &scene, &moved);
    assert_eq!(
        viewport.meshes.stats, cached,
        "camera-only changes reuse vector uploads"
    );
    let face = scene.object(ObjectId(1)).unwrap().mesh.faces[0].id;
    scene
        .execute(Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![face],
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport.meshes.stats.normal_uploads, cached.normal_uploads,
        "selection does not rebuild normals"
    );
    scene
        .execute(Command::SetMaterial {
            name: "Parity".into(),
            material: Material {
                name: "Parity".into(),
                roughness: 0.72,
                ..Default::default()
            },
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport.meshes.stats.normal_uploads, cached.normal_uploads,
        "materials do not rebuild normals"
    );
    viewport.normals.length = 1.0;
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport.meshes.stats.normal_uploads,
        cached.normal_uploads + 1
    );
    let uploads = viewport.meshes.stats.normal_uploads;
    viewport.normals.xray = true;
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport.meshes.stats.normal_uploads, uploads,
        "X-ray only changes the pipeline"
    );
    scene.execute(Command::ClearSelection).unwrap();
    scene
        .execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Lift".into(),
        })
        .unwrap();
    let object = scene.object(ObjectId(1)).unwrap();
    let shape_key_id = object.shape_keys[0].id;
    let vertices = object
        .mesh
        .vertices
        .iter()
        .map(|v| ezee_core::ShapeKeyVertex {
            vertex_id: v.id,
            position: [v.position[0], v.position[1], v.position[2] + 0.5],
        })
        .collect();
    scene
        .execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id,
            vertices,
        })
        .unwrap();
    for (frame, weight) in [(0.0, 0.0), (10.0, 1.0)] {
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
    let shape_start = pixels(&mut viewport, &scene, &camera);
    let uploads = viewport.meshes.stats.normal_uploads;
    scene.execute(Command::SetFrame { frame: 10.0 }).unwrap();
    let before = scene.summary().unwrap();
    assert_ne!(pixels(&mut viewport, &scene, &camera), shape_start);
    assert!(
        viewport.meshes.stats.normal_uploads > uploads,
        "shape-key frames invalidate normal origins"
    );
    assert_eq!(scene.summary().unwrap(), before);
    scene.execute(Command::SetFrame { frame: 0.0 }).unwrap();
    scene
        .execute(Command::AddArray {
            object_id: ObjectId(1),
            name: "Normal copies".into(),
            count: 2,
            offset: [3.0, 0.0, 0.0],
            object_offset: Transform::default(),
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert!(viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("60 vectors"));
    pixels_with_preview(&mut viewport, &scene, &camera, None, true);
    assert!(viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("30 vectors"));
    let source = pixels_with_preview(&mut viewport, &scene, &camera, None, true);
    let source_uploads = viewport.meshes.stats.normal_uploads;
    scene.execute(Command::SetFrame { frame: 10.0 }).unwrap();
    assert_eq!(
        pixels_with_preview(&mut viewport, &scene, &camera, None, true),
        source
    );
    assert_eq!(viewport.meshes.stats.normal_uploads, source_uploads);
    let settings = viewport.normals;
    let before = scene.summary().unwrap();
    viewport.request_resource_rebuild(ViewportRecoveryReason::ResourceInvalidated);
    assert_eq!(
        pixels_with_preview(&mut viewport, &scene, &camera, None, true),
        source
    );
    assert_eq!(viewport.normals, settings);
    assert_eq!(scene.summary().unwrap(), before);
    scene
        .execute(Command::Hide {
            object_id: ObjectId(1),
            hidden: true,
        })
        .unwrap();
    assert_eq!(
        diagnostic_pixel_counts(&pixels(&mut viewport, &scene, &camera)),
        (0, 0)
    );
    assert!(viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("0 vectors"));
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_normal_diagnostics -- --ignored --nocapture"]
fn gpu_normal_diagnostics_depth_and_through_surface_policy() {
    let mut scene = Scene::default();
    for (width, z) in [(2.0, 0.0), (4.0, 1.0)] {
        scene
            .execute(Command::CreatePlane {
                name: format!("Sheet {z}"),
                width,
                length: width,
                segments_x: 1,
                segments_y: 1,
            })
            .unwrap();
        let id = scene.selection().active_object.unwrap();
        scene
            .execute(Command::Transform {
                object_id: id,
                transform: Transform {
                    translation: [0.0, 0.0, z],
                    ..Default::default()
                },
            })
            .unwrap();
    }
    scene.execute(Command::ClearSelection).unwrap();
    let camera = Camera {
        yaw: 0.0,
        pitch: 0.9,
        distance: 7.0,
        ..Default::default()
    };
    let mut viewport = viewport();
    viewport.overlays = ViewportOverlays {
        grid: false,
        axes: false,
        floor: false,
    };
    viewport.display_mode = ViewportDisplayMode::FaceOrientation;
    viewport.normals = ViewportNormalDiagnostics {
        faces: true,
        length: 0.4,
        ..Default::default()
    };
    let before = scene.summary().unwrap();
    let occluded = pixels(&mut viewport, &scene, &camera);
    assert!(diagnostic_pixel_counts(&occluded).0 > 3);
    assert_eq!(scene.summary().unwrap(), before);
    scene
        .execute(Command::Hide {
            object_id: ObjectId(1),
            hidden: true,
        })
        .unwrap();
    assert_eq!(
        pixels(&mut viewport, &scene, &camera),
        occluded,
        "covered sheet vectors must fail depth"
    );
    viewport.normals.xray = true;
    let front_only = pixels(&mut viewport, &scene, &camera);
    scene
        .execute(Command::Hide {
            object_id: ObjectId(1),
            hidden: false,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let through = pixels(&mut viewport, &scene, &camera);
    assert!(
        diagnostic_pixel_counts(&through).0 > diagnostic_pixel_counts(&front_only).0 + 3,
        "through-surfaces must reveal hidden normal rays"
    );
    viewport.normals.xray = false;
    assert_eq!(pixels(&mut viewport, &scene, &camera), occluded);
    assert_eq!(scene.summary().unwrap(), before);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_normal_diagnostics -- --ignored --nocapture"]
fn gpu_normal_diagnostics_global_budget_reports_truncation_and_recovers() {
    let mut scene = Scene::default();
    for name in [
        "Normal allocation A",
        "Normal allocation B",
        "Normal allocation C",
        "Normal allocation D",
    ] {
        scene
            .execute(Command::CreatePlane {
                name: name.into(),
                width: 2.0,
                length: 2.0,
                segments_x: 64,
                segments_y: 52,
            })
            .unwrap();
    }
    scene.execute(Command::ClearSelection).unwrap();
    let mut viewport = viewport();
    viewport.normals = ViewportNormalDiagnostics {
        corners: true,
        ..Default::default()
    };
    let camera = Camera::default();
    let before = scene.summary().unwrap();
    pixels(&mut viewport, &scene, &camera);
    let vectors = viewport
        .meshes
        .normal_draws()
        .map(|(_, count)| count / 2)
        .collect::<Vec<_>>();
    assert_eq!(
        vectors,
        vec![13_312, 13_312, 13_312, 10_064],
        "one deterministic scene-wide budget"
    );
    assert!(viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("50000 of 53248"));
    assert!(viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("display limited"));
    assert_eq!(scene.summary().unwrap(), before);
    let uploads = viewport.meshes.stats.normal_uploads;
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport.meshes.stats.normal_uploads, uploads,
        "truncated diagnostics remain cached"
    );
    scene
        .execute(Command::Hide {
            object_id: ObjectId(1),
            hidden: true,
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport
            .meshes
            .normal_draws()
            .map(|(_, count)| count / 2)
            .sum::<u32>(),
        39_936
    );
    assert!(!viewport
        .normal_diagnostics_status()
        .unwrap()
        .contains("display limited"));
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_face_orientation -- --ignored --nocapture"]
fn gpu_face_orientation_tracks_winding_camera_and_transform_without_material_coverage() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 0]))
        .save(dir.path().join("alpha.png"))
        .unwrap();
    let mut scene = Scene::default();
    let mut material = texture_alpha_material(MaterialBlendMode::AlphaMask, 0.0, 1.0);
    let id = texture_alpha_plane(&mut scene, "Orientation", 2.0, [0.0; 3], material.clone());
    scene.execute(Command::ClearSelection).unwrap();
    scene.save_as(dir.path().join("orientation.ezee")).unwrap();
    let camera = texture_alpha_camera();
    let mut viewport = viewport();
    viewport.overlays = ViewportOverlays {
        grid: false,
        axes: false,
        floor: false,
    };
    let clear = texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 70);
    let before = scene.summary().unwrap();
    let cached = viewport.meshes.stats;
    let shadow_builds = viewport.shadows.builds;
    viewport.display_mode = ViewportDisplayMode::FaceOrientation;
    let front = pixels(&mut viewport, &scene, &camera);
    let blue = texture_alpha_pixel(&front, 70);
    assert_eq!(blue, [56, 118, 243], "fronts must be unlit diagnostic blue");
    assert_ne!(
        blue, clear,
        "fully transparent material must remain diagnosable"
    );
    assert_eq!(viewport.meshes.stats, cached, "mode changes reuse geometry");
    assert_eq!(
        viewport.shadows.builds, shadow_builds,
        "mode changes reuse shadows"
    );
    viewport.effects.xray = true;
    assert_eq!(
        pixels(&mut viewport, &scene, &camera),
        front,
        "X-ray must not weaken diagnostic visibility"
    );
    viewport.effects.xray = false;
    let reverse_camera = Camera {
        pitch: -std::f32::consts::FRAC_PI_2,
        ..camera
    };
    let red = texture_alpha_pixel(&pixels(&mut viewport, &scene, &reverse_camera), 70);
    assert_eq!(red, [243, 56, 44], "the back of an open sheet must be red");
    // The document currently allows positive object scale only. Exercise the
    // viewport transform-preview contract directly: one reflection changes
    // raster winding even though inverse-transpose shading normals stay up.
    for (scale, expected) in [([-1.0, 1.0, 1.0], red), ([-1.0, -1.0, 1.0], blue)] {
        let transform = Transform {
            scale,
            ..Default::default()
        };
        assert_eq!(
            texture_alpha_pixel(
                &pixels_with_preview(
                    &mut viewport,
                    &scene,
                    &camera,
                    Some((id, &transform)),
                    false
                ),
                70,
            ),
            expected,
            "diagnostics must follow transformed winding for {scale:?}"
        );
    }
    viewport.display_mode = ViewportDisplayMode::MaterialPreview;
    assert_eq!(
        texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 70),
        clear
    );
    assert_eq!(
        scene.summary().unwrap(),
        before,
        "viewing never mutates the document"
    );

    for mode in [MaterialBlendMode::Opaque, MaterialBlendMode::Blend] {
        material.blend_mode = mode;
        scene
            .execute(Command::SetMaterial {
                name: material.name.clone(),
                material: material.clone(),
            })
            .unwrap();
        let before = scene.summary().unwrap();
        viewport.display_mode = ViewportDisplayMode::FaceOrientation;
        assert_eq!(
            texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 70),
            blue
        );
        assert_eq!(scene.summary().unwrap(), before);
    }
    let face_ids = scene
        .object(id)
        .unwrap()
        .mesh
        .faces
        .iter()
        .map(|face| face.id)
        .collect();
    scene
        .execute(Command::FlipNormals {
            object_id: id,
            face_ids,
        })
        .unwrap();
    let selected_before = scene.summary().unwrap();
    let selected_red = texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 70);
    assert!(
        selected_red[0] > 200 && selected_red[1] < 70 && selected_red[2] < 70,
        "an active back face stays red instead of mixing to orange: {selected_red:?}"
    );
    assert_ne!(selected_red, red, "selection retains its brightness cue");
    assert_eq!(scene.summary().unwrap(), selected_before);
    // Flip Normals also selects its target faces; remove the deliberate
    // brightness cue before comparing the exact unselected back-face color.
    scene.execute(Command::ClearSelection).unwrap();
    let before = scene.summary().unwrap();
    assert_eq!(
        texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 70),
        red
    );
    assert_eq!(scene.summary().unwrap(), before);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_face_orientation -- --ignored --nocapture"]
fn gpu_face_orientation_preserves_mirror_winding_source_cage_and_selected_face_feedback() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Mirrored sheet".into(),
            width: 1.0,
            length: 2.0,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    let id = ObjectId(1);
    let targets = ezee_core::ComponentTargets {
        vertices: scene
            .object(id)
            .unwrap()
            .mesh
            .vertices
            .iter()
            .map(|v| v.id)
            .collect(),
        ..Default::default()
    };
    scene
        .execute(Command::TransformComponents {
            object_id: id,
            targets,
            transform: Transform {
                translation: [1.0, 0.0, 0.0],
                ..Default::default()
            },
            space: ezee_core::TransformSpace::Local,
            pivot: None,
        })
        .unwrap();
    scene
        .execute(Command::AddMirror {
            object_id: id,
            name: "Winding-correct mirror".into(),
            axis: ezee_core::MirrorAxis::X,
            merge: false,
            clipping: false,
            bisect: false,
            merge_distance: 0.0001,
        })
        .unwrap();
    scene.execute(Command::ClearSelection).unwrap();
    let camera = texture_alpha_camera();
    let mut viewport = viewport();
    viewport.display_mode = ViewportDisplayMode::FaceOrientation;
    viewport.overlays = ViewportOverlays {
        grid: false,
        axes: false,
        floor: false,
    };
    let before = scene.summary().unwrap();
    let evaluated = pixels(&mut viewport, &scene, &camera);
    let blue = [56, 118, 243];
    assert_eq!(
        texture_alpha_pixel(&evaluated, 32),
        blue,
        "mirrored modifier output retains front winding"
    );
    assert_eq!(texture_alpha_pixel(&evaluated, 96), blue);
    let source = pixels_with_preview(&mut viewport, &scene, &camera, None, true);
    assert_ne!(
        texture_alpha_pixel(&source, 32),
        blue,
        "source cage excludes the mirrored sheet"
    );
    assert_eq!(texture_alpha_pixel(&source, 96), blue);
    assert_eq!(scene.summary().unwrap(), before);

    let face_ids = scene
        .object(id)
        .unwrap()
        .mesh
        .faces
        .iter()
        .map(|face| face.id)
        .collect();
    scene
        .execute(Command::SelectFaces {
            object_id: id,
            face_ids,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let selected = pixels_with_preview(&mut viewport, &scene, &camera, None, true);
    let selected_blue = texture_alpha_pixel(&selected, 96);
    assert!(
        selected_blue[2] > selected_blue[0] && selected_blue[2] > selected_blue[1],
        "selection retains diagnostic hue: {selected_blue:?}"
    );
    assert_ne!(
        selected_blue, blue,
        "selected faces retain a visible fill cue"
    );
    let changed = source
        .chunks_exact(4)
        .zip(selected.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 32,
        "selected topology and source-cage feedback remain visible"
    );
    assert_eq!(scene.summary().unwrap(), before);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_texture_alpha_visibility -- --ignored --nocapture"]
fn gpu_texture_alpha_visibility_respects_modes_factor_reload_and_fallback() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::from_fn(8, 4, |x, _| {
        image::Rgba([128, 128, 128, if x < 4 { 0 } else { 255 }])
    })
    .save(dir.path().join("alpha.png"))
    .unwrap();
    let mut scene = Scene::default();
    let mut material = texture_alpha_material(MaterialBlendMode::AlphaMask, 1.0, 0.0);
    material.emission_color = [1.0, 0.0, 0.0];
    material.emission_strength = 1.0;
    let id = texture_alpha_plane(&mut scene, "Pattern", 2.0, [0.0; 3], material.clone());
    scene.execute(Command::ClearSelection).unwrap();
    scene.render_settings.lights.clear();
    scene.render_settings.environment = [0.0; 3];
    scene.save_as(dir.path().join("alpha.ezee")).unwrap();
    let mut viewport = viewport();
    let camera = texture_alpha_camera();
    scene
        .execute(Command::Hide {
            object_id: id,
            hidden: true,
        })
        .unwrap();
    let background = pixels(&mut viewport, &scene, &camera);
    scene
        .execute(Command::Hide {
            object_id: id,
            hidden: false,
        })
        .unwrap();
    let masked = pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        texture_alpha_pixel(&masked, 46),
        texture_alpha_pixel(&background, 46)
    );
    let opaque_texel = texture_alpha_pixel(&masked, 82);
    assert!(opaque_texel[0] > 100 && opaque_texel[2] == 0);
    material.blend_mode = MaterialBlendMode::Opaque;
    material.base_color[3] = 0.0;
    material.transmission = 1.0;
    scene
        .execute(Command::SetMaterial {
            name: material.name.clone(),
            material: material.clone(),
        })
        .unwrap();
    let opaque = pixels(&mut viewport, &scene, &camera);
    assert_eq!(texture_alpha_pixel(&opaque, 46), opaque_texel);
    material.blend_mode = MaterialBlendMode::AlphaMask;
    material.base_color[3] = 0.49;
    material.transmission = 0.0;
    scene
        .execute(Command::SetMaterial {
            name: material.name.clone(),
            material: material.clone(),
        })
        .unwrap();
    let below = pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        texture_alpha_pixel(&below, 82),
        texture_alpha_pixel(&background, 82)
    );
    material.blend_mode = MaterialBlendMode::Blend;
    material.base_color[3] = 0.5;
    material.transmission = 0.5;
    scene
        .execute(Command::SetMaterial {
            name: material.name.clone(),
            material: material.clone(),
        })
        .unwrap();
    let blend = pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        texture_alpha_pixel(&blend, 46),
        texture_alpha_pixel(&background, 46)
    );
    assert!(texture_alpha_pixel(&blend, 82)[0] < opaque_texel[0]);
    material.blend_mode = MaterialBlendMode::AlphaMask;
    material.base_color[3] = 1.0;
    material.transmission = 0.0;
    scene
        .execute(Command::SetMaterial {
            name: material.name.clone(),
            material: material.clone(),
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    let before = scene.digest().unwrap();
    let builds = viewport.shadows.builds;
    image::RgbaImage::from_pixel(8, 4, image::Rgba([128, 128, 128, 255]))
        .save(dir.path().join("alpha.png"))
        .unwrap();
    viewport.textures.reload();
    let reloaded = pixels(&mut viewport, &scene, &camera);
    assert_eq!(texture_alpha_pixel(&reloaded, 46), opaque_texel);
    assert!(
        viewport.shadows.builds > builds,
        "reload invalidates alpha shadow data"
    );
    assert_eq!(scene.digest().unwrap(), before);
    image::RgbaImage::from_pixel(8, 4, image::Rgba([128, 128, 128, 128]))
        .save(dir.path().join("alpha.png"))
        .unwrap();
    viewport.textures.reload();
    assert_eq!(
        texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 46),
        opaque_texel,
        "128/255 alpha stays linear in an sRGB texture"
    );
    material.base_color[3] = 0.99;
    scene
        .execute(Command::SetMaterial {
            name: material.name.clone(),
            material: material.clone(),
        })
        .unwrap();
    assert_eq!(
        texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 46),
        texture_alpha_pixel(&background, 46),
        "factor multiplies sampled alpha before the mask threshold"
    );
    material.base_color[3] = 1.0;
    scene
        .execute(Command::SetMaterial {
            name: material.name.clone(),
            material: material.clone(),
        })
        .unwrap();
    std::fs::remove_file(dir.path().join("alpha.png")).unwrap();
    viewport.textures.reload();
    assert_eq!(
        texture_alpha_pixel(&pixels(&mut viewport, &scene, &camera), 46),
        opaque_texel
    );
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_texture_alpha_shadow -- --ignored --nocapture"]
fn gpu_texture_alpha_shadow_holes_match_cpu_and_blend_attenuation() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::from_fn(8, 4, |x, _| {
        image::Rgba([255, 255, 255, if x < 4 { 0 } else { 255 }])
    })
    .save(dir.path().join("alpha.png"))
    .unwrap();
    let mut scene = Scene::default();
    texture_alpha_plane(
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
    let mut material = texture_alpha_material(MaterialBlendMode::AlphaMask, 1.0, 0.0);
    texture_alpha_plane(
        &mut scene,
        "Off-camera alpha blocker",
        2.0,
        [2.0, 0.0, 2.0],
        material.clone(),
    );
    scene.execute(Command::ClearSelection).unwrap();
    scene.render_settings.lights = vec![PointLight {
        position: [4.0, 0.0, 4.0],
        intensity: 100.0,
        ..Default::default()
    }];
    scene.render_settings.environment = [0.0; 3];
    let camera = texture_alpha_camera();
    scene.render_settings.camera = RenderCamera {
        position: camera.eye().to_array(),
        target: [0.0; 3],
        up: camera.view_up().to_array(),
        fov_degrees: 45.0,
        ..RenderCamera::default()
    };
    scene.render_settings.width = 128;
    scene.render_settings.height = 128;
    scene.render_settings.samples = 16;
    scene.render_settings.max_bounces = 0;
    scene.save_as(dir.path().join("shadow-alpha.ezee")).unwrap();
    let mut viewport = viewport();
    assert!(viewport.shadows_supported);
    for (mode, factor, transmission) in [
        (MaterialBlendMode::AlphaMask, 1.0, 0.0),
        (MaterialBlendMode::Blend, 0.5, 0.5),
        (MaterialBlendMode::Opaque, 0.0, 1.0),
    ] {
        material.blend_mode = mode;
        material.base_color[3] = factor;
        material.transmission = transmission;
        scene
            .execute(Command::SetMaterial {
                name: material.name.clone(),
                material: material.clone(),
            })
            .unwrap();
        let gpu = pixels(&mut viewport, &scene, &camera);
        let cpu = ezee_core::render_with_projection_at(
            &scene,
            &scene.render_settings,
            0.0,
            &ezee_core::RenderControl::default(),
            ezee_core::RenderProjection::Orthographic { vertical_span: 4.0 },
        )
        .unwrap();
        for x in [46, 82] {
            let a = texture_alpha_pixel(&gpu, x);
            let b = texture_alpha_pixel(&cpu.pixels, x);
            assert!(
                a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3),
                "mode {mode:?} pixel {x}: GPU {a:?}, CPU {b:?}"
            );
        }
        match mode {
            MaterialBlendMode::AlphaMask => {
                assert!(texture_alpha_pixel(&gpu, 46)[0] > 20);
                assert_eq!(texture_alpha_pixel(&gpu, 82), [0; 3]);
            }
            MaterialBlendMode::Blend => assert!(texture_alpha_pixel(&gpu, 82)[0] > 0),
            MaterialBlendMode::Opaque => assert_eq!(texture_alpha_pixel(&gpu, 46), [0; 3]),
        }
    }
    image::RgbaImage::from_fn(8, 4, |x, _| {
        image::Rgba([255, 255, 255, if x < 4 { 0 } else { 128 }])
    })
    .save(dir.path().join("alpha.png"))
    .unwrap();
    viewport.textures.reload();
    for (mode, factor, transmission) in [
        (MaterialBlendMode::AlphaMask, 1.0, 0.0),
        (MaterialBlendMode::AlphaMask, 0.99, 0.0),
        (MaterialBlendMode::Blend, 0.5, 0.5),
    ] {
        material.blend_mode = mode;
        material.base_color[3] = factor;
        material.transmission = transmission;
        scene
            .execute(Command::SetMaterial {
                name: material.name.clone(),
                material: material.clone(),
            })
            .unwrap();
        let gpu = pixels(&mut viewport, &scene, &camera);
        let cpu = ezee_core::render_with_projection_at(
            &scene,
            &scene.render_settings,
            0.0,
            &ezee_core::RenderControl::default(),
            ezee_core::RenderProjection::Orthographic { vertical_span: 4.0 },
        )
        .unwrap();
        for x in [46, 82] {
            let a = texture_alpha_pixel(&gpu, x);
            let b = texture_alpha_pixel(&cpu.pixels, x);
            assert!(
                a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3),
                "linear 128 alpha {mode:?}/{factor} at {x}: GPU {a:?}, CPU {b:?}"
            );
        }
        if mode == MaterialBlendMode::AlphaMask {
            assert_eq!(texture_alpha_pixel(&gpu, 82)[0] == 0, factor == 1.0);
        }
    }
    let before = pixels(&mut viewport, &scene, &camera);
    scene
        .execute(Command::UvTransform {
            object_id: ObjectId(2),
            face_ids: Vec::new(),
            translation: [-1.0, 2.0],
            rotation_degrees: 0.0,
            scale: [1.0; 2],
            pivot: [0.0; 2],
        })
        .unwrap();
    let repeated = pixels(&mut viewport, &scene, &camera);
    for x in [46, 82] {
        assert_eq!(
            texture_alpha_pixel(&repeated, x),
            texture_alpha_pixel(&before, x),
            "negative/repeated UVs preserve shadow alpha"
        );
    }
    scene
        .execute(Command::AttachObjects {
            target_object_id: ObjectId(1),
            object_ids: vec![ObjectId(2)],
            bake_evaluated: false,
            evaluation_target: Default::default(),
        })
        .unwrap();
    scene.execute(Command::ClearSelection).unwrap();
    let attached = pixels(&mut viewport, &scene, &camera);
    for x in [46, 82] {
        assert_eq!(
            texture_alpha_pixel(&attached, x),
            texture_alpha_pixel(&repeated, x),
            "face-slot alpha shadows survive object attachment"
        );
    }
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_texture_alpha_budget -- --ignored --nocapture"]
fn gpu_texture_alpha_budget_fallback_recovers_on_supported_payload() {
    use crate::shadows::{AlphaImage, Coverage};
    let mut viewport = viewport();
    let image = ezee_core::TextureImage {
        width: 2,
        height: 2,
        rgba: [255, 255, 255, 128].repeat(4),
        color_space: ezee_core::TextureColorSpace::Srgb,
        digest: "budget".into(),
    };
    let images = [Some(Arc::new(AlphaImage::from_image(&image).unwrap()))];
    let triangle = ShadowTriangle::new([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])
        .with_material(
            Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
            Coverage {
                opacity: 1.0,
                transmission: 0.0,
                mode: 0,
                textured: true,
            },
            0,
        );
    assert!(viewport
        .shadows
        .update_bounded(&viewport.state.device, vec![triangle], &images, 96)
        .unwrap());
    assert!(viewport.shadow_fallback_reason().is_some());
    assert_eq!(viewport.shadows.node_count, 0);
    assert!(viewport
        .shadows
        .update_bounded(&viewport.state.device, Vec::new(), &images, 96)
        .unwrap());
    assert!(
        viewport.shadow_fallback_reason().is_none(),
        "a smaller scene clears the fallback at the same budget"
    );
    assert!(viewport
        .shadows
        .update(&viewport.state.device, vec![triangle], &images)
        .unwrap());
    assert!(viewport.shadow_fallback_reason().is_none());
    assert!(viewport.shadows.node_count > 0);
    assert!(
        !viewport
            .shadows
            .update(&viewport.state.device, vec![triangle], &images)
            .unwrap(),
        "warm alpha uploads are cached"
    );
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_render_state_replacement -- --ignored --nocapture"]
fn gpu_render_state_replacement_rebuilds_viewport_resources_and_preserves_scene() {
    let mut viewport = viewport();
    let (scene, camera) = fixture();
    let before = scene.digest().unwrap();
    let epoch = viewport.resource_epoch();
    viewport.request_resource_rebuild(ViewportRecoveryReason::DeviceLost);
    assert!(matches!(
        viewport.gpu_status(),
        ViewportGpuStatus::RebuildPending {
            reason: ViewportRecoveryReason::DeviceLost
        }
    ));
    let config = egui_wgpu::WgpuConfiguration::default();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let replacement = block_on(egui_wgpu::RenderState::create(
        &config, &instance, None, None, 1, false,
    ))
    .expect("replacement GPU state should be creatable");
    viewport.replace_render_state(replacement);
    assert_eq!(viewport.gpu_status(), ViewportGpuStatus::Ready);
    assert_eq!(viewport.resource_epoch(), epoch.wrapping_add(1));
    viewport
        .render(&scene, &camera, [128, 128], None, false)
        .unwrap();
    assert_eq!(scene.digest().unwrap(), before);
}

#[test]
#[ignore = "requires a native GPU"]
fn gpu_shadows_match_cpu_for_independent_lights_hidden_blockers_and_light_distance() {
    let mut viewport = viewport();
    assert!(viewport.shadows_supported);
    let (mut scene, camera) = shadow_fixture();
    let before = scene.summary().unwrap();
    let blocked = assert_sample_matches_cpu(&mut viewport, &scene, &camera);
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(blocked[0], 0, "red light is occluded");
    assert!(blocked[2] > 10, "blue light remains visible");
    let builds = viewport.shadows.builds;
    let uploads = viewport.meshes.stats.draw_uploads;
    pixels(&mut viewport, &scene, &camera);
    let mut orbit = camera.clone();
    orbit.yaw += 0.1;
    pixels(&mut viewport, &scene, &orbit);
    assert_eq!(
        viewport.meshes.stats.draw_uploads, uploads,
        "camera movement reuses scene vertex buffers"
    );
    scene
        .execute(Command::SelectObject { id: ObjectId(1) })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert!(
        viewport.meshes.stats.draw_uploads > uploads,
        "selection overlay changes re-upload only the affected draw"
    );
    assert_eq!(
        viewport.shadows.builds, builds,
        "camera and selection reuse the BVH"
    );
    scene
        .execute(Command::Hide {
            object_id: ObjectId(2),
            hidden: true,
        })
        .unwrap();
    let lit = assert_sample_matches_cpu(&mut viewport, &scene, &camera);
    assert!(lit[0] > 10 && lit[2] == blocked[2]);
    assert_eq!(viewport.shadows.builds, builds + 1);
    scene
        .execute(Command::Hide {
            object_id: ObjectId(2),
            hidden: false,
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(2),
            transform: Transform {
                translation: [-2.5, 0.0, 6.0],
                ..Default::default()
            },
        })
        .unwrap();
    assert_eq!(
        assert_sample_matches_cpu(&mut viewport, &scene, &camera),
        lit,
        "geometry beyond the point light cannot cast a shadow"
    );
    scene
        .execute(Command::Delete {
            object_id: ObjectId(2),
        })
        .unwrap();
    assert_eq!(
        assert_sample_matches_cpu(&mut viewport, &scene, &camera),
        lit
    );
}

#[test]
#[ignore = "requires a native GPU"]
fn gpu_shadow_cache_tracks_transform_modeling_previews_animation_and_empty_scenes() {
    let mut viewport = viewport();
    let (mut scene, camera) = shadow_fixture();
    let blocked = sample(&pixels(&mut viewport, &scene, &camera));
    let before = scene.summary().unwrap();
    let moved = Transform {
        translation: [-2.5, 0.0, 6.0],
        ..Default::default()
    };
    let lit = sample(&pixels_with_preview(
        &mut viewport,
        &scene,
        &camera,
        Some((ObjectId(2), &moved)),
        false,
    ));
    assert!(lit[0] > 10 && blocked[0] == 0);
    assert_eq!(scene.summary().unwrap(), before);
    assert_eq!(
        sample(&pixels(&mut viewport, &scene, &camera)),
        blocked,
        "cancel restores shadow"
    );

    let candidate = scene
        .preview_commands(vec![Command::Transform {
            object_id: ObjectId(2),
            transform: moved.clone(),
        }])
        .unwrap();
    assert_eq!(candidate.revision, scene.revision);
    assert_eq!(sample(&pixels(&mut viewport, &candidate, &camera)), lit);
    assert_eq!(sample(&pixels(&mut viewport, &scene, &camera)), blocked);

    let local_builds = viewport.meshes.stats.local_builds;
    let topology_candidate = scene
        .preview_commands(vec![Command::Inset {
            object_id: ObjectId(1),
            face_ids: vec![ezee_core::ComponentId(10)],
            amount: 0.1,
        }])
        .unwrap();
    assert_eq!(topology_candidate.revision, scene.revision);
    pixels(&mut viewport, &topology_candidate, &camera);
    assert!(
        viewport.meshes.stats.local_builds > local_builds,
        "same-revision topology candidates rebuild from their actual mesh"
    );
    assert_eq!(sample(&pixels(&mut viewport, &scene, &camera)), blocked);

    for (frame, transform) in [
        (0.0, scene.object(ObjectId(2)).unwrap().transform.clone()),
        (10.0, moved),
    ] {
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(2),
                keyframe: ezee_core::TransformKeyframe {
                    frame,
                    transform,
                    interpolation: ezee_core::Interpolation::Linear,
                },
            })
            .unwrap();
    }
    scene.execute(Command::SetFrame { frame: 10.0 }).unwrap();
    assert_eq!(
        assert_sample_matches_cpu(&mut viewport, &scene, &camera),
        lit
    );
    scene.execute(Command::SetFrame { frame: 0.0 }).unwrap();
    assert_eq!(
        assert_sample_matches_cpu(&mut viewport, &scene, &camera),
        blocked
    );
    scene
        .execute(Command::Delete {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene
        .execute(Command::Delete {
            object_id: ObjectId(2),
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(viewport.shadows.node_count, 0);
}

#[test]
#[ignore = "requires a native GPU"]
fn gpu_shadow_capability_fallback_keeps_material_preview_functional() {
    let normal = viewport();
    let mut viewport = Viewport::with_shadow_support(normal.state.clone(), false);
    let (scene, camera) = shadow_fixture();
    assert!(!viewport.shadows_supported);
    let lit = sample(&pixels(&mut viewport, &scene, &camera));
    assert!(lit[0] > 10 && lit[2] > 10);
    assert_eq!(viewport.shadows.node_count, 0);
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_property_animation -- --ignored --nocapture"]
fn gpu_property_animation_samples_materials_and_invalidates_geometry_on_frame_changes() {
    use ezee_core::{
        Interpolation, MaterialProperty, ModifierProperty, PropertyKeyframe, PropertyTarget,
        PropertyValue,
    };
    let mut viewport = viewport();
    let mut reference_viewport = Viewport::new(viewport.state.clone());
    let (mut scene, camera) = fixture();
    set_lights(
        &mut scene,
        vec![PointLight {
            name: "Key".into(),
            position: [1.0, 1.0, 5.0],
            color: [1.0; 3],
            intensity: 40.0,
        }],
    );
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Bevel".into(),
            width: 0.08,
            segments: 2,
            profile: 0.5,
            edge_mask: Vec::new(),
            vertex_mask: Vec::new(),
        })
        .unwrap();
    let modifier_id = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
    let width_target = PropertyTarget::Modifier {
        object_id: ObjectId(1),
        modifier_id,
        property: ModifierProperty::BevelWidth,
    };
    let material_target = PropertyTarget::Material {
        material: "Parity".into(),
        property: MaterialProperty::BaseColor,
    };
    let roughness_target = PropertyTarget::Material {
        material: "Parity".into(),
        property: MaterialProperty::Roughness,
    };
    for (frame, width, color, roughness) in [
        (0.0, 0.02, [0.65, 0.05, 0.02], 0.15),
        (24.0, 0.35, [0.02, 0.1, 0.8], 0.9),
    ] {
        for (target, value) in [
            (width_target.clone(), PropertyValue::Scalar(width)),
            (material_target.clone(), PropertyValue::Vector3(color)),
            (roughness_target.clone(), PropertyValue::Scalar(roughness)),
        ] {
            scene
                .execute(Command::SetPropertyKeyframe {
                    target,
                    keyframe: PropertyKeyframe {
                        frame,
                        value,
                        interpolation: Interpolation::Linear,
                    },
                })
                .unwrap();
        }
    }
    let mut prior_pixels = None;
    for frame in [0.0, 6.0, 12.0, 24.0, 0.0] {
        scene.execute(Command::SetFrame { frame }).unwrap();
        let before = scene.summary().unwrap();
        let animated = pixels(&mut viewport, &scene, &camera);
        assert_eq!(scene.summary().unwrap(), before);
        let modifier = scene
            .object(ObjectId(1))
            .unwrap()
            .modifier_at(modifier_id, frame)
            .unwrap();
        let material = scene.material_at("Parity", frame).unwrap();
        let mut reference = scene.clone();
        for target in [&width_target, &material_target, &roughness_target] {
            reference
                .execute(Command::ClearPropertyTrack {
                    target: target.clone(),
                })
                .unwrap();
        }
        reference
            .execute(Command::SetModifier {
                object_id: ObjectId(1),
                modifier,
            })
            .unwrap();
        reference
            .execute(Command::SetMaterial {
                name: "Parity".into(),
                material,
            })
            .unwrap();
        assert_eq!(
            animated,
            pixels(&mut reference_viewport, &reference, &camera),
            "animated viewport differs from sampled static reference at {frame}"
        );
        if let Some(previous) = prior_pixels.replace(animated.clone()) {
            assert_ne!(
                animated, previous,
                "frame changes must update geometry/shading"
            );
        }
    }
    assert_eq!(
        viewport.meshes.stats.local_builds, 5,
        "every animated geometry frame rebuilds its local cache"
    );
    scene
        .execute(Command::ClearPropertyTrack {
            target: width_target,
        })
        .unwrap();
    pixels(&mut viewport, &scene, &camera);
    let stats = viewport.meshes.stats;
    let bvh = viewport.shadows.builds;
    scene.execute(Command::SetFrame { frame: 24.0 }).unwrap();
    pixels(&mut viewport, &scene, &camera);
    assert_eq!(
        viewport.meshes.stats.local_builds, stats.local_builds,
        "material animation reuses geometry"
    );
    assert_eq!(
        viewport.shadows.builds, bvh,
        "material animation reuses shadow geometry"
    );
    assert!(
        viewport.meshes.stats.draw_uploads > stats.draw_uploads,
        "material animation refreshes PBR vertex data"
    );
    eprintln!("Property GPU parity: 5 sampled-static frame comparisons, frame cache invalidation, material-only geometry/BVH reuse passed");
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_simple_deform -- --ignored --nocapture"]
fn gpu_simple_deform_animated_preview_matches_sampled_static_settings() {
    use ezee_core::{
        Interpolation, ModifierProperty, PropertyKeyframe, PropertyTarget, PropertyValue,
        SimpleDeformAxis, SimpleDeformMode,
    };
    let mut viewport = viewport();
    let mut reference_viewport = Viewport::new(viewport.state.clone());
    let camera = Camera {
        distance: 8.0,
        ..Camera::default()
    };
    let mut comparisons = 0;
    for mode in [
        SimpleDeformMode::Bend,
        SimpleDeformMode::Twist,
        SimpleDeformMode::Taper,
    ] {
        for axis in [
            SimpleDeformAxis::X,
            SimpleDeformAxis::Y,
            SimpleDeformAxis::Z,
        ] {
            let mut scene = Scene::default();
            scene
                .execute(Command::CreateCylinder {
                    name: "GPU deformation".into(),
                    radius: 0.4,
                    depth: 4.0,
                    segments: 12,
                    height_segments: 12,
                    capped: true,
                })
                .unwrap();
            scene
                .execute(Command::AddSimpleDeform {
                    object_id: ObjectId(1),
                    name: "Simple Deform".into(),
                    mode,
                    axis,
                    angle_degrees: 0.0,
                    factor: 0.0,
                    length: 4.0,
                    origin: [0.0; 3],
                    limits: None,
                    falloff: 0.0,
                })
                .unwrap();
            scene.execute(Command::ClearSelection).unwrap();
            let modifier_id = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
            let target = PropertyTarget::Modifier {
                object_id: ObjectId(1),
                modifier_id,
                property: if mode == SimpleDeformMode::Taper {
                    ModifierProperty::SimpleDeformFactor
                } else {
                    ModifierProperty::SimpleDeformAngle
                },
            };
            for (frame, amount) in [
                (0.0, 0.0),
                (
                    24.0,
                    if mode == SimpleDeformMode::Taper {
                        0.5
                    } else {
                        60.0
                    },
                ),
            ] {
                scene
                    .execute(Command::SetPropertyKeyframe {
                        target: target.clone(),
                        keyframe: PropertyKeyframe {
                            frame,
                            value: PropertyValue::Scalar(amount),
                            interpolation: Interpolation::Linear,
                        },
                    })
                    .unwrap();
            }
            for frame in [0.0, 12.0, 24.0] {
                scene.execute(Command::SetFrame { frame }).unwrap();
                let before = scene.summary().unwrap();
                let animated = pixels(&mut viewport, &scene, &camera);
                assert_eq!(scene.summary().unwrap(), before);
                let modifier = scene
                    .object(ObjectId(1))
                    .unwrap()
                    .modifier_at(modifier_id, frame)
                    .unwrap();
                let mut reference = scene.clone();
                reference
                    .execute(Command::ClearPropertyTrack {
                        target: target.clone(),
                    })
                    .unwrap();
                reference
                    .execute(Command::SetModifier {
                        object_id: ObjectId(1),
                        modifier,
                    })
                    .unwrap();
                assert_eq!(
                    animated,
                    pixels(&mut reference_viewport, &reference, &camera),
                    "Simple Deform GPU mismatch: {mode:?}/{axis:?}/{frame}"
                );
                comparisons += 1;
            }
        }
    }
    eprintln!("Simple Deform GPU parity: {comparisons} mode/axis/frame comparisons passed");
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_uv_transform -- --ignored --nocapture"]
fn gpu_uv_transform_checker_pixels_match_explicit_uv_set_without_moving_geometry() {
    use ezee_core::{FaceUv, TextureColorSpace, TextureRef};

    let directory = tempfile::tempdir().unwrap();
    let checker_path = directory.path().join("checker.png");
    let mut checker = image::RgbaImage::new(16, 16);
    for (x, y, pixel) in checker.enumerate_pixels_mut() {
        let even = ((x / 2) + (y / 2)) % 2 == 0;
        *pixel = if even {
            image::Rgba([245, 38, 34, 255])
        } else {
            image::Rgba([30, 80, 245, 255])
        };
    }
    checker.save(&checker_path).unwrap();

    let scene_path = directory.path().join("uv-transform.ezee");
    let mut base = Scene::default();
    base.execute(Command::CreatePlane {
        name: "UV checker".into(),
        width: 2.0,
        length: 2.0,
        segments_x: 2,
        segments_y: 2,
    })
    .unwrap();
    base.execute(Command::CreateMaterial {
        material: Material {
            name: "Checker".into(),
            base_color: [1.0; 4],
            base_color_texture: Some(TextureRef {
                path: "checker.png".into(),
                color_space: TextureColorSpace::Srgb,
            }),
            roughness: 0.35,
            ..Default::default()
        },
    })
    .unwrap();
    base.execute(Command::AssignMaterial {
        object_id: ObjectId(1),
        material: "Checker".into(),
    })
    .unwrap();
    base.execute(Command::UvBoxProject {
        object_id: ObjectId(1),
        tiles_per_meter: 1.0,
    })
    .unwrap();
    base.save_as(&scene_path).unwrap();
    set_lights(
        &mut base,
        vec![PointLight {
            name: "UV key".into(),
            position: [0.0, 0.0, 4.0],
            color: [1.0; 3],
            intensity: 45.0,
        }],
    );
    let source_mesh = base.object(ObjectId(1)).unwrap().mesh.clone();

    let camera = Camera {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: std::f32::consts::FRAC_PI_2,
        distance: 5.0,
        orthographic: false,
        ..Camera::default()
    };
    let mut viewport = viewport();
    let mut reference_viewport = Viewport::new(viewport.state.clone());
    let baseline = pixels(&mut viewport, &base, &camera);
    let baseline_stats = viewport.meshes.stats;
    let baseline_shadows = viewport.meshes.shadow_triangles();
    let baseline_shadow_builds = viewport.shadows.builds;
    assert_eq!(viewport.textures.diagnostics.len(), 1);
    assert_eq!(viewport.textures.diagnostics[0].status, "ready");

    let mut transformed = base.clone();
    transformed
        .execute(Command::UvTransform {
            object_id: ObjectId(1),
            face_ids: Vec::new(),
            translation: [0.37, -0.21],
            rotation_degrees: 37.0,
            scale: [0.83, 1.27],
            pivot: [0.15, -0.2],
        })
        .unwrap();
    let transformed_mesh = transformed.object(ObjectId(1)).unwrap().mesh.clone();
    assert_eq!(
        transformed_mesh.vertices, source_mesh.vertices,
        "UV transforms must preserve source vertex positions"
    );
    assert_eq!(
        transformed_mesh.faces, source_mesh.faces,
        "UV transforms must preserve source topology"
    );
    assert_ne!(
        transformed_mesh.uv0, source_mesh.uv0,
        "the numeric UV transform must change mapped corners"
    );
    let transformed_pixels = pixels(&mut viewport, &transformed, &camera);
    assert!(
        viewport.meshes.stats.local_builds > baseline_stats.local_builds
            && viewport.meshes.stats.draw_uploads > baseline_stats.draw_uploads,
        "UV edits must refresh the cached UV vertex data"
    );
    assert_eq!(
        viewport
            .meshes
            .shadow_triangles()
            .iter()
            .map(ShadowTriangle::positions)
            .collect::<Vec<_>>(),
        baseline_shadows
            .iter()
            .map(ShadowTriangle::positions)
            .collect::<Vec<_>>(),
        "UV edits preserve exact world-space shadow geometry"
    );
    assert_eq!(
        viewport.shadows.builds, baseline_shadow_builds,
        "fully opaque image UV edits reuse the shadow BVH"
    );
    let changed_pixels = baseline
        .chunks_exact(4)
        .zip(transformed_pixels.chunks_exact(4))
        .filter(|(before, after)| before[..3] != after[..3])
        .count();
    assert!(
        changed_pixels > 32,
        "UV transform must update checker pixels, changed only {changed_pixels}"
    );

    let mut reference = base.clone();
    let faces = transformed_mesh
        .uv0
        .iter()
        .map(|(face_id, corners)| FaceUv {
            face_id: *face_id,
            corners: corners.clone(),
        })
        .collect();
    reference
        .execute(Command::UvSet {
            object_id: ObjectId(1),
            faces,
        })
        .unwrap();
    let reference_mesh = reference.object(ObjectId(1)).unwrap().mesh.clone();
    assert_eq!(reference_mesh.vertices, source_mesh.vertices);
    assert_eq!(reference_mesh.faces, source_mesh.faces);
    assert_eq!(reference_mesh.uv0, transformed_mesh.uv0);
    assert_eq!(
        transformed_pixels,
        pixels(&mut reference_viewport, &reference, &camera),
        "UvTransform and an explicit UvSet must feed identical UV buffers"
    );
    eprintln!(
        "UV GPU parity: checker readback changed {changed_pixels} pixels; transformed UvTransform matched explicit UvSet"
    );
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_normal_height_maps -- --ignored --nocapture"]
fn gpu_normal_height_maps_change_material_preview_pixels() {
    use ezee_core::{TextureColorSpace, TextureRef};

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
    let scene_path = directory.path().join("normal-height.ezee");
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
            material: Material {
                name: "Mapped".into(),
                base_color: [0.5, 0.5, 0.5, 1.0],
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
    set_lights(
        &mut scene,
        vec![PointLight {
            name: "Map key".into(),
            position: [2.0, -2.0, 4.0],
            intensity: 70.0,
            ..Default::default()
        }],
    );
    scene.save_as(&scene_path).unwrap();
    let camera = Camera {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: std::f32::consts::FRAC_PI_2,
        distance: 5.0,
        ..Camera::default()
    };
    let mut viewport = viewport();
    let flat = pixels(&mut viewport, &scene, &camera);
    scene
        .execute(Command::SetMaterial {
            name: "Mapped".into(),
            material: Material {
                name: "Mapped".into(),
                base_color: [0.5, 0.5, 0.5, 1.0],
                normal_texture: Some(TextureRef {
                    path: "normal.png".into(),
                    color_space: TextureColorSpace::Linear,
                }),
                height_texture: Some(TextureRef {
                    path: "height.png".into(),
                    color_space: TextureColorSpace::Linear,
                }),
                normal_scale: 1.0,
                height_scale: 0.1,
                ..Default::default()
            },
        })
        .unwrap();
    let mapped = pixels(&mut viewport, &scene, &camera);
    assert_ne!(flat, mapped);
    assert!(
        viewport
            .textures
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.status == "ready")
            .count()
            >= 2
    );
}

#[test]
#[ignore = "requires a native GPU; run cargo test -p ezee-app gpu_light_presets -- --ignored --nocapture"]
fn gpu_light_presets_match_explicit_settings_and_reuse_geometry_and_shadow_caches() {
    use ezee_core::LightPreset;
    let light = |name: &str, position, color, intensity| PointLight {
        name: name.into(),
        position,
        color,
        intensity,
    };
    let presets = [
        (
            LightPreset::Studio,
            [0.08, 0.10, 0.14],
            vec![
                light("Studio Key", [4.0, -4.0, 6.0], [1.0, 0.95, 0.9], 250.0),
                light("Studio Fill", [-4.0, -2.0, 3.0], [0.75, 0.85, 1.0], 90.0),
            ],
        ),
        (
            LightPreset::ThreePoint,
            [0.015, 0.02, 0.03],
            vec![
                light("Key", [4.0, -4.0, 5.0], [1.0, 0.88, 0.75], 300.0),
                light("Fill", [-4.0, -2.0, 2.0], [0.65, 0.8, 1.0], 80.0),
                light("Rim", [1.0, 4.0, 5.0], [1.0; 3], 400.0),
            ],
        ),
        (
            LightPreset::Product,
            [0.18; 3],
            vec![
                light("Product Key", [3.0, -4.0, 5.0], [1.0; 3], 350.0),
                light("Product Fill", [-4.0, -2.0, 3.0], [1.0; 3], 225.0),
            ],
        ),
        (
            LightPreset::Overcast,
            [0.35, 0.4, 0.5],
            vec![light(
                "Overcast Sky",
                [0.0, -1.0, 8.0],
                [0.9, 0.95, 1.0],
                100.0,
            )],
        ),
    ];
    let (base, camera) = fixture();
    let mut viewport = viewport();
    let mut reference_viewport = Viewport::new(viewport.state.clone());
    pixels(&mut viewport, &base, &camera);
    let geometry = viewport.meshes.stats;
    let bvh_builds = viewport.shadows.builds;
    let shadow_triangles = viewport.meshes.shadow_triangles();
    let mut readbacks = Vec::new();
    for (preset, environment, lights) in presets {
        let mut scene = base.clone();
        scene.execute(Command::ApplyLightPreset { preset }).unwrap();
        assert_eq!(scene.render_settings.environment, environment);
        assert_eq!(scene.render_settings.lights, lights);
        let summary = scene.summary().unwrap();
        let actual = pixels(&mut viewport, &scene, &camera);
        assert_eq!(scene.summary().unwrap(), summary);
        let mut reference = base.clone();
        reference
            .execute(Command::SetRenderSettings {
                settings: RenderSettings {
                    environment,
                    lights,
                    ..base.render_settings.clone()
                },
            })
            .unwrap();
        assert_eq!(
            actual,
            pixels(&mut reference_viewport, &reference, &camera),
            "preset {preset:?} differs from explicit saved lighting"
        );
        assert_eq!(
            viewport.meshes.stats, geometry,
            "lighting-only preset {preset:?} rebuilt geometry or draw buffers"
        );
        assert_eq!(
            viewport.shadows.builds, bvh_builds,
            "lighting-only preset {preset:?} rebuilt shadow BVH"
        );
        assert_eq!(viewport.meshes.shadow_triangles(), shadow_triangles);
        readbacks.push(actual);
    }
    assert!(
        readbacks.iter().skip(1).any(|image| *image != readbacks[0]),
        "different presets must reach the shader and change pixels"
    );
    eprintln!("Light preset GPU parity: four command/static comparisons passed; distinct lighting readbacks and geometry/shadow cache reuse verified");
}
