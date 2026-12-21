use ezee_core::{
    Command, EzeeError, LinearRenderFrameMetadata, LinearRenderImage, Material, MaterialBlendMode,
    ObjectId, PointLight, RenderCamera, RenderControl, RenderProjection, RenderSettings, Scene,
};
use image::{ImageDecoder, ImageFormat};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    io::{Cursor, Seek, SeekFrom, Write},
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

struct TrackingAllocator;
thread_local! {
    static TRACK_ALLOCATIONS: Cell<bool> = const { Cell::new(false) };
    static LARGEST_ALLOCATION: Cell<usize> = const { Cell::new(0) };
}

fn track_allocation(size: usize) {
    let _ = TRACK_ALLOCATIONS.try_with(|track| {
        if track.get() {
            let _ = LARGEST_ALLOCATION.try_with(|largest| largest.set(largest.get().max(size)));
        }
    });
}

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        track_allocation(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        track_allocation(size);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

fn measured<T>(operation: impl FnOnce() -> T) -> (T, usize) {
    LARGEST_ALLOCATION.with(|largest| largest.set(0));
    TRACK_ALLOCATIONS.with(|track| track.set(true));
    let value = operation();
    TRACK_ALLOCATIONS.with(|track| track.set(false));
    let largest = LARGEST_ALLOCATION.with(Cell::get);
    (value, largest)
}

fn settings() -> RenderSettings {
    RenderSettings {
        width: 24,
        height: 18,
        samples: 4,
        max_bounces: 0,
        lights: Vec::new(),
        environment: [4.25, 0.125, 12.0],
        seed: 42,
        ..RenderSettings::default()
    }
}

fn digest(pixels: &[[f32; 3]]) -> String {
    let mut bytes = Vec::new();
    for pixel in pixels {
        for channel in pixel {
            bytes.extend_from_slice(&channel.to_le_bytes());
        }
    }
    blake3::hash(&bytes).to_hex().to_string()
}

fn decode(bytes: &[u8]) -> image::Rgb32FImage {
    let decoder = image::codecs::openexr::OpenExrDecoder::new(Cursor::new(bytes)).unwrap();
    assert_eq!(decoder.color_type(), image::ColorType::Rgb32F);
    assert_eq!(
        decoder.original_color_type(),
        image::ExtendedColorType::Rgb32F
    );
    image::load_from_memory_with_format(bytes, ImageFormat::OpenExr)
        .unwrap()
        .into_rgb32f()
}

fn encoded(image: &LinearRenderImage) -> Vec<u8> {
    let mut destination = Cursor::new(Vec::new());
    image
        .encode_exr(&mut destination, &RenderControl::default())
        .unwrap();
    destination.into_inner()
}

#[test]
fn actual_exr_decodes_as_rgb_float32_with_untonemapped_hdr_and_explicit_metadata() {
    let scene = Scene::default();
    let settings = settings();
    let image = ezee_core::render_linear_scene(&scene, &settings).unwrap();
    assert!(image
        .pixels
        .iter()
        .all(|pixel| *pixel == settings.environment));
    assert_eq!(image.digest, digest(&image.pixels));
    let bytes = encoded(&image);
    assert_eq!(&bytes[..4], &[0x76, 0x2f, 0x31, 0x01]);
    let decoded = decode(&bytes);
    assert_eq!(decoded.dimensions(), (settings.width, settings.height));
    for (actual, expected) in decoded.pixels().zip(&image.pixels) {
        assert_eq!(actual.0.map(f32::to_bits), expected.map(f32::to_bits));
    }
    let metadata = exr::meta::MetaData::read_from_buffered(Cursor::new(&bytes), true).unwrap();
    assert_eq!(metadata.headers.len(), 1);
    let header = &metadata.headers[0];
    assert_eq!(header.channels.list.len(), 3);
    assert_eq!(
        header
            .channels
            .list
            .iter()
            .map(|channel| channel.name.to_string())
            .collect::<Vec<_>>(),
        ["B", "G", "R"]
    );
    assert!(header
        .channels
        .list
        .iter()
        .all(|channel| channel.sample_type == exr::meta::attribute::SampleType::F32));
    assert_eq!(header.compression, exr::meta::attribute::Compression::ZIP16);
    let chromaticities = header.shared_attributes.chromaticities.unwrap();
    assert_eq!(chromaticities.red, exr::math::Vec2(0.64, 0.33));
    assert_eq!(chromaticities.white, exr::math::Vec2(0.3127, 0.3290));
    for (name, expected) in [
        ("ezeeColorSpace", "scene_linear_srgb"),
        ("ezeeAlphaPolicy", "none_opaque_composited"),
        ("ezeePixelDigest", image.digest.as_str()),
    ] {
        assert_eq!(
            header.own_attributes.other[&exr::prelude::Text::from(name)],
            exr::prelude::AttributeValue::Text(exr::prelude::Text::from(expected))
        );
    }
}

fn emissive_plane() -> (Scene, RenderSettings) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreatePlane {
            name: "Known emissive radiance".into(),
            width: 100.0,
            length: 100.0,
            segments_x: 1,
            segments_y: 1,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "HDR emitter".into(),
                base_color: [0.0, 0.0, 0.0, 1.0],
                emission_color: [1.0, 0.5, 0.125],
                emission_strength: 8.0,
                ..Material::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "HDR emitter".into(),
        })
        .unwrap();
    let settings = RenderSettings {
        camera: RenderCamera {
            position: [0.0, 0.0, 3.0],
            target: [0.0; 3],
            up: [0.0, 1.0, 0.0],
            focus_distance: 3.0,
            ..RenderCamera::default()
        },
        environment: [2.0, 1.0, 0.5],
        ..settings()
    };
    (scene, settings)
}

#[test]
fn independently_known_emission_and_blend_composite_radiance_survive_exr_without_alpha() {
    let (mut scene, settings) = emissive_plane();
    for (blend, expected) in [(false, [8.0, 4.0, 1.0]), (true, [3.5, 1.75, 0.625])] {
        if blend {
            let mut material = scene.materials()["HDR emitter"].clone();
            material.blend_mode = MaterialBlendMode::Blend;
            material.base_color[3] = 0.25;
            scene
                .execute(Command::SetMaterial {
                    name: "HDR emitter".into(),
                    material,
                })
                .unwrap();
        }
        let image = ezee_core::render_linear_scene(&scene, &settings).unwrap();
        assert!(image.pixels.iter().all(|pixel| *pixel == expected));
        for pixel in decode(&encoded(&image)).pixels() {
            assert_eq!(pixel.0, expected);
        }
    }
}

#[test]
fn codec_preserves_f32_precision_sign_and_values_beyond_half_float_range() {
    let pixels = vec![
        [70_000.0, -0.125, 1.234_567_8],
        [0.000_000_123_456_78, 98_765.43, 0.75],
        [10.5, 2.25, 0.0],
        [-0.0, 4.125, 100_000.0],
    ];
    let image = LinearRenderImage {
        width: 2,
        height: 2,
        digest: digest(&pixels),
        pixels,
        triangle_count: 0,
        assets: Vec::new(),
    };
    let bytes = encoded(&image);
    // EXR attribute order is legal but not canonical; sample bits and their
    // explicit little-endian digest carry the determinism contract.
    assert_eq!(decode(&bytes), decode(&encoded(&image)));
    for (decoded, original) in decode(&bytes).pixels().zip(&image.pixels) {
        assert_eq!(decoded.0.map(f32::to_bits), original.map(f32::to_bits));
    }
}

#[test]
fn shared_samples_keep_png_exact_and_linear_deterministic_for_pinhole_dof_and_orthographic() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Shared sample compatibility".into(),
            size: 2.0,
        })
        .unwrap();
    let mut settings = RenderSettings {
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
    };
    let original = scene.summary().unwrap();
    let legacy = ezee_core::render_scene(&scene, &settings).unwrap();
    assert_eq!(
        legacy.digest,
        "9f9d242e80df19ab40a0389d333c8e3fd7fe99993113f5df75ed4fc96a88584e"
    );
    for projection in [
        RenderProjection::Perspective,
        RenderProjection::Orthographic { vertical_span: 5.0 },
    ] {
        for aperture in [0.0, 0.25] {
            settings.camera.aperture_radius = aperture;
            settings.camera.focus_distance = 4.0;
            let linear = ezee_core::render_linear_with_projection_at(
                &scene,
                &settings,
                0.0,
                &RenderControl::default(),
                projection,
            )
            .unwrap();
            let again = ezee_core::render_linear_with_projection_at(
                &scene,
                &settings,
                0.0,
                &RenderControl::default(),
                projection,
            )
            .unwrap();
            assert_eq!(linear.pixels, again.pixels);
            assert_eq!(linear.digest, again.digest);
            let png = ezee_core::render_with_projection_at(
                &scene,
                &settings,
                0.0,
                &RenderControl::default(),
                projection,
            )
            .unwrap();
            let display = linear.to_display_image().unwrap();
            assert_eq!(display.pixels, png.pixels);
            assert_eq!(display.digest, png.digest);
            assert_eq!(display.triangle_count, png.triangle_count);
            assert_eq!(linear.digest, digest(&linear.pixels));
        }
    }
    assert_eq!(scene.summary().unwrap(), original);
}

#[test]
fn synced_atomic_exr_rejects_overwrite_invalid_extension_and_failed_output_without_partial_files() {
    let image = ezee_core::render_linear_scene(&Scene::default(), &settings()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("beauty.EXR");
    image.save_exr(&path, false).unwrap();
    let first = std::fs::read(&path).unwrap();
    assert!(image.save_exr(&path, false).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), first);
    image.save_exr(&path, true).unwrap();
    let replaced = std::fs::read(&path).unwrap();
    assert_eq!(decode(&replaced), decode(&first));
    let first = replaced;
    assert!(image
        .save_exr(directory.path().join("wrong.png"), false)
        .is_err());
    assert!(image
        .save_exr(directory.path().join("missing/failure.exr"), false)
        .is_err());
    let control = RenderControl::default();
    control.cancelled.store(true, Ordering::Release);
    assert!(matches!(
        image.save_exr_with_control(&path, true, &control),
        Err(EzeeError::RenderCancelled)
    ));
    assert!(matches!(
        image.save_exr_with_control(directory.path().join("cancelled.exr"), false, &control),
        Err(EzeeError::RenderCancelled)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), first);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);

    let mut invalid = image;
    invalid.pixels[0][0] = f32::NAN;
    assert!(invalid.save_exr(&path, true).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), first);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}

struct CancelDuringEncoding<'a> {
    cursor: Cursor<Vec<u8>>,
    control: &'a RenderControl,
    written: usize,
}

impl Write for CancelDuringEncoding<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let count = self.cursor.write(bytes)?;
        self.written += count;
        if self.written > 256 {
            self.control.cancelled.store(true, Ordering::Release);
        }
        Ok(count)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.cursor.flush()
    }
}

impl Seek for CancelDuringEncoding<'_> {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.cursor.seek(position)
    }
}

#[test]
fn cancellation_interrupts_linear_samples_and_exr_encoding_not_just_startup() {
    let scene = Scene::default();
    let mut large_settings = settings();
    large_settings.width = 256;
    large_settings.height = 1024;
    large_settings.samples = 256;
    let control = Arc::new(RenderControl::default());
    let worker_control = Arc::clone(&control);
    let worker = std::thread::spawn(move || {
        ezee_core::render_linear_with_control(&scene, &large_settings, &worker_control)
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while control.completed_rows.load(Ordering::Acquire) < 1 && !worker.is_finished() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    control.cancelled.store(true, Ordering::Release);
    assert!(matches!(
        worker.join().unwrap(),
        Err(EzeeError::RenderCancelled)
    ));
    assert!(control.completed_rows.load(Ordering::Acquire) < 1024);
    let image = ezee_core::render_linear_scene(&Scene::default(), &settings()).unwrap();
    let encode_control = RenderControl::default();
    let mut writer = CancelDuringEncoding {
        cursor: Cursor::new(Vec::new()),
        control: &encode_control,
        written: 0,
    };
    assert!(matches!(
        image.encode_exr(&mut writer, &encode_control),
        Err(EzeeError::RenderCancelled)
    ));
    assert!(writer.written > 0);
    assert!(writer.written < encoded(&image).len());
}

#[test]
fn linear_frame_range_matches_single_frames_and_preserves_metadata_scene_and_counters() {
    let scene = Scene::default();
    let settings = settings();
    let original = scene.summary().unwrap();
    let control = RenderControl::default();
    let mut emitted = Vec::new();
    let metadata = ezee_core::render_linear_frame_range(
        &scene,
        &settings,
        2.0,
        3.0,
        0.5,
        &control,
        |frame, image| {
            emitted.push(frame);
            let still = ezee_core::render_linear_scene_at(&scene, &settings, frame).unwrap();
            assert_eq!(image.pixels, still.pixels);
            assert_eq!(image.digest, still.digest);
            Ok(format!("frame-{frame}.exr"))
        },
    )
    .unwrap();
    assert_eq!(emitted, [2.0, 2.5, 3.0]);
    assert_eq!(control.completed_frames.load(Ordering::Relaxed), 3);
    assert_eq!(
        control.completed_rows.load(Ordering::Relaxed),
        settings.height
    );
    for item in metadata {
        assert_eq!(item.format, "exr");
        assert_eq!(item.color_space, "scene_linear_srgb");
        assert_eq!(item.channels, "RGB");
        assert_eq!(item.sample_type, "float32");
        assert_eq!(item.alpha, "none_opaque_composited");
        assert_eq!(item.digest_encoding, "row_major_rgb_f32_le");
        assert_eq!(item.camera, settings.camera);
        assert_eq!(item.seed, settings.seed);
    }
    assert_eq!(scene.summary().unwrap(), original);
    let control = RenderControl::default();
    let result =
        ezee_core::render_linear_frame_range(&scene, &settings, 0.0, 1.0, 1.0, &control, |_, _| {
            control.cancelled.store(true, Ordering::Release);
            Ok("first.exr".into())
        });
    assert!(matches!(result, Err(EzeeError::RenderCancelled)));
    assert_eq!(control.completed_frames.load(Ordering::Relaxed), 1);
}

#[test]
fn invalid_frames_ranges_projection_and_image_sizes_reject_before_output_or_large_allocation() {
    let scene = Scene::default();
    let settings = settings();
    for frame in [f32::NAN, f32::INFINITY, -1.0, 1_000_001.0] {
        assert!(ezee_core::render_linear_scene_at(&scene, &settings, frame).is_err());
    }
    for (start, end, step) in [
        (f32::NAN, 1.0, 1.0),
        (0.0, f32::INFINITY, 1.0),
        (-1.0, 1.0, 1.0),
        (2.0, 1.0, 1.0),
        (0.0, 1.0, 0.0),
        (0.0, 1.0, f32::MIN_POSITIVE),
        (0.0, 10_000.0, 1.0),
    ] {
        assert!(ezee_core::render_linear_frame_range(
            &scene,
            &settings,
            start,
            end,
            step,
            &RenderControl::default(),
            |_, _| panic!("invalid range must not emit an image"),
        )
        .is_err());
    }
    assert!(ezee_core::render_linear_with_projection_at(
        &scene,
        &settings,
        0.0,
        &RenderControl::default(),
        RenderProjection::Orthographic {
            vertical_span: f32::NAN
        },
    )
    .is_err());
    let mut invalid_settings = settings;
    invalid_settings.width = u32::MAX;
    assert!(ezee_core::render_linear_scene(&scene, &invalid_settings).is_err());
    for (width, height, pixels) in [(u32::MAX, 4096, Vec::new()), (2, 2, vec![[0.0; 3]])] {
        let image = LinearRenderImage {
            width,
            height,
            pixels,
            digest: String::new(),
            triangle_count: 0,
            assets: Vec::new(),
        };
        assert!(image
            .encode_exr(Cursor::new(Vec::new()), &RenderControl::default())
            .is_err());
        assert!(image.to_display_image().is_err());
    }
}

#[test]
fn png_path_keeps_its_single_byte_buffer_and_linear_preview_is_only_explicit() {
    let scene = Scene::default();
    let settings = RenderSettings {
        width: 256,
        height: 256,
        samples: 1,
        ..settings()
    };
    let count = settings.width as usize * settings.height as usize;
    let (png, largest_png) = measured(|| ezee_core::render_scene(&scene, &settings).unwrap());
    assert_eq!(png.pixels.len(), count * 4);
    assert!(
        largest_png <= count * 4,
        "PNG unexpectedly allocated a float-size image: {largest_png}"
    );
    let (linear, largest_linear) =
        measured(|| ezee_core::render_linear_scene(&scene, &settings).unwrap());
    assert_eq!(linear.pixels.len(), count);
    assert_eq!(largest_linear, count * 12);
    let (preview, largest_preview) = measured(|| linear.to_display_image().unwrap());
    assert_eq!(preview.pixels, png.pixels);
    assert_eq!(largest_preview, count * 4);
    let float_metadata =
        LinearRenderFrameMetadata::from_image(&scene, &settings, 0.0, &linear, None);
    assert_eq!(float_metadata.digest, linear.digest);
    let png_metadata =
        ezee_core::RenderFrameMetadata::from_image(&scene, &settings, 0.0, &png, None);
    let png_wire = serde_json::to_value(png_metadata).unwrap();
    for field in [
        "format",
        "color_space",
        "channels",
        "sample_type",
        "alpha",
        "digest_encoding",
    ] {
        assert!(
            png_wire.get(field).is_none(),
            "legacy PNG metadata unexpectedly changed"
        );
    }
}
