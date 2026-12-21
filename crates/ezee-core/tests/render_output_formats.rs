//! Exercise the public format contract through the same RPC paths agents use.
use ezee_core::{
    protocol, Command, RenderControl, RenderFrameMetadata, RenderJobManager, RenderOutputFormat,
    RenderSettings, Scene,
};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn settings() -> RenderSettings {
    RenderSettings {
        width: 16,
        height: 12,
        samples: 1,
        max_bounces: 0,
        environment: [4.25, 0.125, 12.0],
        lights: Vec::new(),
        seed: 17,
        ..RenderSettings::default()
    }
}

fn fixture() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Format integration".into(),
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

fn snapshot(scene: &Scene) -> Value {
    json!({
        "document": serde_json::to_value(scene).unwrap(),
        "digest": scene.digest().unwrap(),
        "journal": scene.command_log_file().unwrap(),
        "can_undo": scene.can_undo(),
        "can_redo": scene.can_redo(),
    })
}

fn request(
    scene: &mut Scene,
    jobs: &RenderJobManager,
    method: &str,
    params: Value,
) -> protocol::Response {
    protocol::handle_line_with_jobs(
        scene,
        &json!({"jsonrpc": "2.0", "id": 42, "method": method, "params": params}).to_string(),
        jobs,
    )
}

fn success(scene: &mut Scene, jobs: &RenderJobManager, method: &str, params: Value) -> Value {
    let response = request(scene, jobs, method, params);
    assert!(response.error.is_none(), "{method}: {response:?}");
    response.result.expect("successful RPC has a result")
}

fn failure(scene: &mut Scene, jobs: &RenderJobManager, method: &str, params: Value) {
    let response = request(scene, jobs, method, params);
    assert!(response.result.is_none(), "{method}: {response:?}");
    assert!(response.error.is_some(), "{method} unexpectedly succeeded");
}

fn wait_terminal(scene: &mut Scene, jobs: &RenderJobManager, job_id: &Value) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let status = success(scene, jobs, "render.job.status", json!({"job_id": job_id}));
        if let Some("completed" | "failed" | "cancelled") = status["state"].as_str() {
            return status;
        }
        assert!(Instant::now() < deadline, "render job timed out: {status}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn assert_image(path: &Path, format: RenderOutputFormat) {
    let bytes = std::fs::read(path).unwrap();
    match format {
        RenderOutputFormat::Png => {
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            let image =
                image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap();
            assert_eq!((image.width(), image.height()), (16, 12));
        }
        RenderOutputFormat::Exr => {
            assert_eq!(&bytes[..4], &[0x76, 0x2f, 0x31, 0x01]);
            let image =
                image::load_from_memory_with_format(&bytes, image::ImageFormat::OpenExr).unwrap();
            assert_eq!((image.width(), image.height()), (16, 12));
            assert_eq!(image.color(), image::ColorType::Rgb32F);
            assert!(image
                .to_rgb32f()
                .pixels()
                .any(|pixel| pixel.0.iter().any(|channel| *channel > 1.0)));
        }
    }
}

fn assert_metadata(value: &Value, path: &Path, frame: f32, format: RenderOutputFormat) {
    assert_eq!(value["path"], path.to_string_lossy().as_ref());
    assert_eq!(value["frame"], json!(frame));
    assert_eq!(value["width"], 16);
    assert_eq!(value["height"], 12);
    assert_eq!(value["samples"], 1);
    assert_eq!(value["seed"], 17);
    assert_eq!(value["triangles"], 12);
    assert_eq!(value["digest"].as_str().unwrap().len(), 64);
    assert!(value["camera"].is_object());
    assert!(value["assets"].is_array());
    match format {
        RenderOutputFormat::Png => {
            for key in [
                "format",
                "color_space",
                "channels",
                "sample_type",
                "alpha",
                "digest_encoding",
            ] {
                assert!(value.get(key).is_none(), "legacy PNG gained {key}");
            }
        }
        RenderOutputFormat::Exr => {
            assert_eq!(value["format"], "exr");
            assert_eq!(value["color_space"], "scene_linear_srgb");
            assert_eq!(value["channels"], "RGB");
            assert_eq!(value["sample_type"], "float32");
            assert_eq!(value["alpha"], "none_opaque_composited");
            assert_eq!(value["digest_encoding"], "row_major_rgb_f32_le");
        }
    }
}

#[test]
fn rpc_stills_infer_format_and_keep_the_legacy_png_metadata_shape() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    for (name, format) in [
        ("display.png", RenderOutputFormat::Png),
        ("linear.EXR", RenderOutputFormat::Exr),
    ] {
        let path = dir.path().join(name);
        let metadata = success(
            &mut scene,
            &jobs,
            "project.render",
            json!({"path": path, "frame": 12.5}),
        );
        assert_image(&path, format);
        assert_metadata(&metadata, &path, 12.5, format);
        if format == RenderOutputFormat::Png {
            let image = ezee_core::render_scene_at(&scene, &scene.render_settings, 12.5).unwrap();
            let legacy = RenderFrameMetadata::from_image(
                &scene,
                &scene.render_settings,
                12.5,
                &image,
                Some(path.to_string_lossy().into_owned()),
            );
            assert_eq!(metadata, serde_json::to_value(legacy).unwrap());
        }
        assert_eq!(snapshot(&scene), before);
    }
}

#[test]
fn rpc_frame_ranges_default_to_png_and_explicit_exr_uses_numbered_linear_files() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    for format in [RenderOutputFormat::Png, RenderOutputFormat::Exr] {
        let output_dir = dir.path().join(format.extension());
        let mut params = json!({"output_dir": output_dir, "start": 1.0, "end": 2.0, "step": 0.5});
        if format == RenderOutputFormat::Exr {
            params["format"] = json!("exr");
        }
        let result = success(&mut scene, &jobs, "project.render_range", params);
        let frames = result["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(result["output_dir"], output_dir.to_string_lossy().as_ref());
        for (index, metadata) in frames.iter().enumerate() {
            let path = output_dir.join(format!("frame_{index:06}.{}", format.extension()));
            assert_metadata(metadata, &path, 1.0 + index as f32 * 0.5, format);
            assert_image(&path, format);
        }
        assert_eq!(std::fs::read_dir(output_dir).unwrap().count(), 3);
        assert_eq!(snapshot(&scene), before);
    }
}

#[test]
fn rpc_jobs_return_the_same_png_and_linear_exr_contract_for_stills_and_ranges() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    for format in [RenderOutputFormat::Png, RenderOutputFormat::Exr] {
        for range in [false, true] {
            let path = dir.path().join(format!("{range}.{}", format.extension()));
            let mut params = if range {
                json!({"output_dir": path, "start": 3.0, "end": 4.0})
            } else {
                json!({"path": path, "frame": 3.0})
            };
            if range && format == RenderOutputFormat::Exr {
                params["format"] = json!("exr");
            }
            let started = success(&mut scene, &jobs, "render.job.start", params);
            assert_eq!(started["project_id"], scene.project_id.to_string());
            assert_eq!(started["revision"], scene.revision);
            assert_eq!(started["kind"], if range { "frame_range" } else { "still" });
            assert_eq!(started["total_frames"], if range { 2 } else { 1 });
            let done = wait_terminal(&mut scene, &jobs, &started["job_id"]);
            assert_eq!(done["state"], "completed", "{done}");
            assert_eq!(done["progress"], 1.0);
            assert_eq!(done["completed_rows"], done["total_rows"]);
            assert!(done.get("error").is_none());
            if range {
                assert_eq!(done["completed_frames"], 2);
                let frames = done["result"]["frames"].as_array().unwrap();
                assert_eq!(frames.len(), 2);
                for (index, metadata) in frames.iter().enumerate() {
                    let output = path.join(format!("frame_{index:06}.{}", format.extension()));
                    assert_metadata(metadata, &output, 3.0 + index as f32, format);
                    assert_image(&output, format);
                }
            } else {
                assert_metadata(&done["result"], &path, 3.0, format);
                assert_image(&path, format);
            }
            assert_eq!(snapshot(&scene), before);
        }
    }
    assert_eq!(jobs.active_count(), 0);
}

#[test]
fn job_start_and_poll_report_the_effective_snapshot_settings_for_stills_and_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let jobs = RenderJobManager::default();
    for range in [false, true] {
        for use_override in [false, true] {
            let mut scene = fixture();
            let path = dir.path().join(format!("{range}-{use_override}.png"));
            let mut params = if range {
                json!({"output_dir": path, "start": 2, "end": 3})
            } else {
                json!({"path": path, "frame": 2})
            };
            let mut expected = scene.render_settings.clone();
            if use_override {
                expected.camera.position = [3.0, -4.0, 6.0];
                expected.camera.fov_degrees = 38.0;
                expected.camera.focus_distance = 6.25;
                expected.samples = 3;
                expected.width = 20;
                expected.height = 14;
                params["settings"] = json!(&expected);
            }
            let revision = scene.revision;
            let start = success(&mut scene, &jobs, "render.job.start", params);
            assert_eq!(start["state"], "queued");
            assert_eq!(start["completed_rows"], 0);
            assert_eq!(start["completed_frames"], 0);
            assert_eq!(start["progress"], 0.0);
            // The job must remain tied to its original settings across later edits.
            let mut changed = scene.render_settings.clone();
            changed.width = 32;
            changed.height = 18;
            changed.samples = 2;
            changed.camera.position = [4.0, -5.0, 7.0];
            scene
                .execute(Command::SetRenderSettings { settings: changed })
                .unwrap();
            let done = wait_terminal(&mut scene, &jobs, &start["job_id"]);
            assert_eq!(done["state"], "completed", "{done}");
            for status in [&start, &done] {
                assert_eq!(status["revision"], revision);
                assert_eq!(status["camera"], json!(&expected.camera));
                assert_eq!(status["samples"], expected.samples);
                assert_eq!(status["width"], expected.width);
                assert_eq!(status["total_rows"], expected.height);
                assert_eq!(status["total_frames"], if range { 2 } else { 1 });
                assert!(status["progress"]
                    .as_f64()
                    .is_some_and(|p| (0.0..=1.0).contains(&p)));
            }
            let frames = if range {
                done["result"]["frames"].as_array().unwrap().as_slice()
            } else {
                std::slice::from_ref(&done["result"])
            };
            assert_eq!(frames.len(), if range { 2 } else { 1 });
            for frame in frames {
                assert_eq!(frame["camera"], start["camera"]);
                assert_eq!(frame["samples"], start["samples"]);
                let (width, height) =
                    image::image_dimensions(frame["path"].as_str().unwrap()).unwrap();
                assert_eq!((width, height), (expected.width, expected.height));
            }
        }
    }
}

#[test]
fn invalid_extensions_and_format_values_reject_without_touching_files_or_scene() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    let protected = dir.path().join("keep.jpg");
    std::fs::write(&protected, b"protected existing output").unwrap();
    for method in ["project.render", "render.job.start"] {
        failure(&mut scene, &jobs, method, json!({"path": protected}));
        failure(
            &mut scene,
            &jobs,
            method,
            json!({"path": dir.path().join("extensionless")}),
        );
    }
    for method in ["project.render_range", "render.job.start"] {
        for format in [json!("jpg"), json!("EXR"), json!(null), json!(12)] {
            let output_dir = dir.path().join("invalid-format");
            failure(
                &mut scene,
                &jobs,
                method,
                json!({"output_dir": output_dir, "start": 0.0, "end": 1.0, "format": format}),
            );
            assert!(!output_dir.exists());
        }
    }
    assert_eq!(
        std::fs::read(protected).unwrap(),
        b"protected existing output"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(jobs.active_count(), 0);
    assert_eq!(snapshot(&scene), before);
}

#[test]
fn protected_stills_and_first_range_frames_survive_sync_and_async_rejection() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    for format in [RenderOutputFormat::Png, RenderOutputFormat::Exr] {
        for range in [false, true] {
            let container = dir
                .path()
                .join(format!("protected-{range}-{}", format.extension()));
            std::fs::create_dir(&container).unwrap();
            let path = container.join(format!("frame_000000.{}", format.extension()));
            std::fs::write(&path, b"keep these exact original bytes").unwrap();
            let params = if range {
                json!({"output_dir": container, "start": 1.0, "end": 2.0, "format": format})
            } else {
                json!({"path": path})
            };
            failure(
                &mut scene,
                &jobs,
                if range {
                    "project.render_range"
                } else {
                    "project.render"
                },
                params.clone(),
            );
            let started = success(&mut scene, &jobs, "render.job.start", params);
            let done = wait_terminal(&mut scene, &jobs, &started["job_id"]);
            assert_eq!(done["state"], "failed", "{done}");
            assert!(done.get("result").is_none());
            assert!(done["error"].is_object());
            assert_eq!(
                std::fs::read(path).unwrap(),
                b"keep these exact original bytes"
            );
            assert_eq!(
                std::fs::read_dir(container).unwrap().count(),
                1,
                "no later frames or temporary files"
            );
            assert_eq!(snapshot(&scene), before);
        }
    }
}

#[test]
fn bounds_including_tiny_steps_fail_before_encoding_or_starting_jobs() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    for format in [RenderOutputFormat::Png, RenderOutputFormat::Exr] {
        for (start, end, step) in [
            (0.0, 1.0, f32::MIN_POSITIVE),
            (0.0, 1.0, f32::from_bits(1)),
            (0.0, 10_000.0, 1.0),
            (0.0, 1.0, 0.0),
            (2.0, 1.0, 1.0),
            (-1.0, 1.0, 1.0),
        ] {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ezee_core::render_range_to_directory(
                    &scene,
                    &settings(),
                    start,
                    end,
                    step,
                    dir.path(),
                    format,
                    false,
                    &RenderControl::default(),
                )
            }));
            assert!(
                outcome.is_ok(),
                "invalid frame bounds must return an error without panicking"
            );
            assert!(outcome.unwrap().is_err());
            let output_dir = dir.path().join("rejected-job");
            failure(
                &mut scene,
                &jobs,
                "render.job.start",
                json!({"output_dir": output_dir, "start": start, "end": end, "step": step, "format": format}),
            );
            assert!(!output_dir.exists());
        }
        let path = dir.path().join(format!("invalid.{}", format.extension()));
        for frame in [-1.0, 1_000_001.0] {
            for method in ["project.render", "render.job.start"] {
                failure(
                    &mut scene,
                    &jobs,
                    method,
                    json!({"path": path, "frame": frame}),
                );
            }
        }
        let excessive = RenderSettings {
            width: 4096,
            height: 4096,
            samples: 17,
            ..settings()
        };
        for method in ["project.render", "render.job.start"] {
            failure(
                &mut scene,
                &jobs,
                method,
                json!({"path": path, "settings": excessive}),
            );
        }
        assert!(!path.exists());
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    assert_eq!(jobs.active_count(), 0);
    assert_eq!(snapshot(&scene), before);
}

#[test]
fn cancelling_live_exr_still_and_range_jobs_preserves_existing_output() {
    let mut scene = fixture();
    let before = snapshot(&scene);
    let jobs = RenderJobManager::default();
    let dir = tempfile::tempdir().unwrap();
    let heavy = RenderSettings {
        width: 1024,
        height: 512,
        samples: 128,
        ..settings()
    };
    for range in [false, true] {
        let container = dir.path().join(format!("cancel-{range}"));
        std::fs::create_dir(&container).unwrap();
        let path = container.join("frame_000000.exr");
        std::fs::write(&path, b"original HDR output").unwrap();
        let params = if range {
            json!({"output_dir": container, "start": 0.0, "end": 3.0, "format": "exr", "overwrite": true, "settings": heavy})
        } else {
            json!({"path": path, "overwrite": true, "settings": heavy})
        };
        let started = success(&mut scene, &jobs, "render.job.start", params);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let status = success(
                &mut scene,
                &jobs,
                "render.job.status",
                json!({"job_id": started["job_id"]}),
            );
            assert!(
                matches!(status["state"].as_str(), Some("queued" | "running")),
                "heavy render finished before cancellation: {status}"
            );
            if status["completed_rows"].as_u64().unwrap() > 0 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "live render did not report row progress"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        let cancelling = success(
            &mut scene,
            &jobs,
            "render.job.cancel",
            json!({"job_id": started["job_id"]}),
        );
        assert_eq!(cancelling["cancel_requested"], true);
        let cancelled = wait_terminal(&mut scene, &jobs, &started["job_id"]);
        assert_eq!(cancelled["state"], "cancelled", "{cancelled}");
        assert_eq!(cancelled["error"]["code"], "render_cancelled");
        assert!(cancelled.get("result").is_none());
        assert!(cancelled["completed_rows"].as_u64().unwrap() < 512);
        assert_eq!(cancelled["completed_frames"], 0);
        assert_eq!(std::fs::read(path).unwrap(), b"original HDR output");
        assert_eq!(std::fs::read_dir(container).unwrap().count(), 1);
        assert_eq!(snapshot(&scene), before);
    }
    assert_eq!(jobs.active_count(), 0);
}

#[test]
fn describe_exposes_object_metadata_schema_with_both_format_variants() {
    let mut scene = fixture();
    let jobs = RenderJobManager::default();
    let before = snapshot(&scene);
    let describe = success(&mut scene, &jobs, "protocol.describe", json!({}));
    let metadata = &describe["render_metadata_schema"];
    assert_eq!(
        metadata["type"], "object",
        "MCP structured output requires an object schema"
    );
    let variants = metadata["anyOf"].as_array().unwrap();
    assert_eq!(variants.len(), 2);
    let definitions = &metadata["definitions"];
    for name in ["RenderFrameMetadata", "LinearRenderFrameMetadata"] {
        assert!(variants
            .iter()
            .any(|variant| variant["$ref"] == format!("#/definitions/{name}")));
        let schema = &definitions[name];
        assert_eq!(schema["type"], "object");
        for field in ["camera", "width", "height", "digest", "frame"] {
            assert!(schema["required"]
                .as_array()
                .unwrap()
                .contains(&json!(field)));
        }
    }
    assert!(definitions["RenderFrameMetadata"]["properties"]
        .get("format")
        .is_none());
    for field in [
        "format",
        "color_space",
        "channels",
        "sample_type",
        "alpha",
        "digest_encoding",
    ] {
        assert!(definitions["LinearRenderFrameMetadata"]["required"]
            .as_array()
            .unwrap()
            .contains(&json!(field)));
    }
    let range = &describe["render_range_schema"];
    assert_eq!(
        range["properties"]["frames"]["items"]["$ref"],
        "#/definitions/RenderOutputMetadata"
    );
    assert_eq!(
        range["definitions"]["RenderOutputMetadata"]["anyOf"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(describe["render_job_status_schema"]["type"], "object");
    assert!(describe["render_job_status_schema"]["properties"]
        .get("result")
        .is_some());
    let event = &describe["render_job_event_schema"];
    assert_eq!(event["type"], "object");
    let event_ref = event["properties"]["status"]["$ref"].as_str().unwrap();
    let event_status = event.pointer(event_ref.strip_prefix('#').unwrap()).unwrap();
    for status in [&describe["render_job_status_schema"], event_status] {
        let required = status["required"].as_array().unwrap();
        for field in [
            "camera",
            "samples",
            "width",
            "total_rows",
            "completed_rows",
            "progress",
        ] {
            assert!(
                required.contains(&json!(field)),
                "status schema missing required {field}"
            );
        }
        assert_eq!(status["properties"]["samples"]["type"], "integer");
        assert_eq!(status["properties"]["width"]["type"], "integer");
    }
    assert_eq!(
        serde_json::to_value(schemars::schema_for!(RenderOutputFormat)).unwrap()["enum"],
        json!(["png", "exr"])
    );
    assert_eq!(snapshot(&scene), before);
}
