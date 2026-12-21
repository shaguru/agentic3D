//! Opt-in wall-clock measurements through the production viewport, without UI/readback.
use super::*;
use serde_json::json;
use std::{io::Write, time::Instant};

fn terrain(side: usize) -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(ezee_core::Command::CreateCube {
            name: "Dense terrain".into(),
            size: 2.0,
        })
        .unwrap();
    let width = side + 1;
    let vertices: Vec<_> = (0..width * width)
        .map(|i| {
            let x = (i % width) as f32 / side as f32 * 20.0 - 10.0;
            let y = (i / width) as f32 / side as f32 * 20.0 - 10.0;
            json!({"id":i + 1, "position":[x, y, 0.3 * (x * 0.7).sin() * (y * 0.6).cos()]})
        })
        .collect();
    // Use the same explicitly triangulated, validation-safe fixture shape as
    // the native interaction probe. The old quad faces crossed a non-planar
    // sinusoid, so a renderer could be benchmarked against a mesh that the
    // committed scene validator would reject.
    let faces: Vec<_> = (0..side * side)
        .flat_map(|i| {
            let a = (i / side) * width + i % side + 1;
            [
                json!({"id":vertices.len() + i * 2 + 1, "vertices":[a, a + 1, a + width + 1]}),
                json!({"id":vertices.len() + i * 2 + 2, "vertices":[a, a + width + 1, a + width]}),
            ]
        })
        .collect();
    let next_component_id = vertices.len() + faces.len() + 1;
    let mesh = json!({"name":"Dense terrain", "next_component_id":next_component_id,
        "vertices":vertices,"faces":faces});
    let mut value = serde_json::to_value(&scene).unwrap();
    value["contents"]["objects"]["1"]["mesh"] = mesh;
    value["contents"]["selection"] =
        json!({"active_object":null,"vertices":[],"edges":[],"faces":[]});
    value["component_watermarks"]["1"] = json!(next_component_id);
    scene = serde_json::from_value(value).unwrap();
    scene.validate().unwrap();
    scene.render_settings.lights = vec![
        ezee_core::PointLight {
            name: "Key".into(),
            position: [-8.0, -8.0, 12.0],
            intensity: 400.0,
            ..Default::default()
        },
        ezee_core::PointLight {
            name: "Fill".into(),
            position: [8.0, -2.0, 8.0],
            intensity: 200.0,
            ..Default::default()
        },
        ezee_core::PointLight {
            name: "Rim".into(),
            position: [0.0, 8.0, 10.0],
            intensity: 300.0,
            ..Default::default()
        },
    ];
    scene
}

#[test]
#[ignore = "requires a native GPU; run release viewport_benchmark with --ignored --nocapture"]
fn viewport_benchmark_dense_terrain() {
    let samples = std::env::var("EZEE_VIEWPORT_BENCH_SAMPLES")
        .map_or(Ok(7), |n| n.parse::<usize>())
        .unwrap();
    assert!((1..=100).contains(&samples));
    let sides = std::env::var("EZEE_VIEWPORT_BENCH_SIDES").unwrap_or_else(|_| "32,64,224".into());
    let mut viewport = super::gpu_tests::viewport();
    let adapter = viewport.state.adapter.get_info();
    let mut cases = Vec::new();
    for side in sides.split(',').map(|s| s.parse::<usize>().unwrap()) {
        assert!((2..=224).contains(&side));
        let scene = terrain(side);
        let source_digest = scene.digest().unwrap();
        let mut camera = Camera {
            distance: 32.0,
            pitch: 0.7,
            ..Default::default()
        };
        let cold_cache_before = viewport.meshes.stats;
        let first = Instant::now();
        viewport
            .render(&scene, &camera, [1280, 720], None, false)
            .unwrap();
        viewport.state.device.poll(wgpu::Maintain::Wait);
        let cold_ms = first.elapsed().as_secs_f64() * 1000.0;
        let cold_cache_after = viewport.meshes.stats;
        let cold_cache = json!({
            "local_builds": cold_cache_after.local_builds - cold_cache_before.local_builds,
            "draw_uploads": cold_cache_after.draw_uploads - cold_cache_before.draw_uploads,
            "world_updates": cold_cache_after.world_updates - cold_cache_before.world_updates,
            "normal_uploads": cold_cache_after.normal_uploads - cold_cache_before.normal_uploads,
        });
        assert_eq!(
            cold_cache["local_builds"], 1,
            "cold render must build exactly one local mesh for one visible object"
        );
        assert_eq!(
            cold_cache["draw_uploads"], 1,
            "cold render must upload exactly one cached draw for one visible object"
        );
        let mut frames = Vec::new();
        let warm_cache_before = viewport.meshes.stats;
        for _ in 0..samples {
            camera.yaw += 0.02;
            let start = Instant::now();
            viewport
                .render(&scene, &camera, [1280, 720], None, false)
                .unwrap();
            let submit_ms = start.elapsed().as_secs_f64() * 1000.0;
            viewport.state.device.poll(wgpu::Maintain::Wait);
            frames.push(json!({"cpu_submit_ms":submit_ms,"completed_frame_ms":start.elapsed().as_secs_f64() * 1000.0}));
        }
        let warm_cache_after = viewport.meshes.stats;
        let warm_cache = json!({
            "local_builds": warm_cache_after.local_builds - warm_cache_before.local_builds,
            "draw_uploads": warm_cache_after.draw_uploads - warm_cache_before.draw_uploads,
            "world_updates": warm_cache_after.world_updates - warm_cache_before.world_updates,
            "normal_uploads": warm_cache_after.normal_uploads - warm_cache_before.normal_uploads,
        });
        assert_eq!(
            warm_cache,
            json!({
                "local_builds": 0, "draw_uploads": 0, "world_updates": 0, "normal_uploads": 0,
            }),
            "camera-only warm renders must reuse cached local and draw data"
        );
        let warm_submit = frames
            .iter()
            .map(|frame| frame["cpu_submit_ms"].as_f64().unwrap())
            .collect::<Vec<_>>();
        let warm_completed = frames
            .iter()
            .map(|frame| frame["completed_frame_ms"].as_f64().unwrap())
            .collect::<Vec<_>>();
        let case = json!({"fixture":"triangulated_deformed_quad_terrain", "source_digest":source_digest,
            "side":side, "vertices":(side+1).pow(2),"faces":side*side*2,"triangles":side*side*2,
            "lights":scene.render_settings.lights.len(),"resolution":[1280,720],
            "cold_completed_frame_ms":cold_ms, "shadow_nodes":viewport.shadows.node_count,
            "shadow_cpu_build_ms":viewport.shadows.last_cpu_build_ms,
            "cache": {"cold_delta": cold_cache, "warm_delta": warm_cache,
                "reuse_verified": true},
            "timing": {"warm_cpu_submit_ms":stats(&warm_submit),
                "warm_completed_frame_ms":stats(&warm_completed)},
            "samples":frames});
        eprintln!("{case}");
        cases.push(case);
    }
    let result = json!({"benchmark":"production_viewport_dense_terrain", "configuration":if cfg!(debug_assertions) {"debug"} else {"release"},
        "platform":std::env::consts::OS,"gpu":adapter.name,"backend":format!("{:?}",adapter.backend),
        "note":"Synchronous render submission + device completion; excludes UI and texture readback. Not a GPU timestamp or an application FPS claim.","cases":cases});
    if let Ok(path) = std::env::var("EZEE_VIEWPORT_BENCH_OUTPUT") {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        file.write_all(serde_json::to_string_pretty(&result).unwrap().as_bytes())
            .unwrap();
    }
}

fn stats(values: &[f64]) -> serde_json::Value {
    assert!(!values.is_empty());
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let p95_index = (sorted.len() * 95).div_ceil(100) - 1;
    let median = if sorted.len() % 2 == 0 {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) * 0.5
    } else {
        sorted[sorted.len() / 2]
    };
    json!({"samples_ms":values,"median_ms":median,"p95_ms":sorted[p95_index],
        "min_ms":sorted[0],"max_ms":sorted[sorted.len() - 1]})
}

#[cfg(test)]
mod fixture_tests {
    use super::*;

    #[test]
    fn dense_fixture_is_valid_and_explicitly_triangulated() {
        for side in [2, 32, 224] {
            let scene = terrain(side);
            scene.validate().unwrap();
            let object = scene.object(ObjectId(1)).unwrap();
            assert_eq!(object.mesh.vertices.len(), (side + 1).pow(2));
            assert_eq!(object.mesh.faces.len(), side * side * 2);
            assert!(object
                .mesh
                .faces
                .iter()
                .all(|face| face.vertices.len() == 3));
            assert_eq!(
                object.mesh.triangles_renderable().unwrap().len(),
                side * side * 2
            );
        }
    }

    #[test]
    fn timing_summary_uses_nearest_rank_p95_and_preserves_raw_samples() {
        let summary = stats(&[3.0, 1.0, 2.0, 8.0]);
        assert_eq!(summary["samples_ms"], json!([3.0, 1.0, 2.0, 8.0]));
        assert_eq!(summary["median_ms"], 2.5);
        assert_eq!(summary["p95_ms"], 8.0);
        assert_eq!(summary["min_ms"], 1.0);
        assert_eq!(summary["max_ms"], 8.0);
    }
}
