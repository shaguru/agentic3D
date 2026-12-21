//! Opt-in single-mesh measurements through the public committed command path.
//! Run in release mode; wall-clock results are evidence, not portable test budgets.
use ezee_core::{
    Command, ComponentId, ComponentTargets, Execution, ExecutionStageTimings, MeshStats, ObjectId,
    Scene, SceneSnapshotTarget, SceneSummaryParams, Transform, TransformSpace,
};
use serde_json::{json, Value};
use std::{
    env,
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn setting(name: &str, default: usize, min: usize, max: usize) -> usize {
    let value = env::var(name)
        .map(|value| {
            value
                .parse::<usize>()
                .expect("benchmark setting must be an integer")
        })
        .unwrap_or(default);
    assert!(
        (min..=max).contains(&value),
        "{name} must be in {min}..={max}"
    );
    value
}

fn sparse_vertex_id(index: usize) -> u64 {
    (index as u64 + 1) * 3
}

fn dense_scene(side: usize) -> (Scene, ComponentId) {
    let width = side + 1;
    let vertex_count = width * width;
    let face_count = side * side;
    // IDs deliberately do not equal array indices, and both arrays are
    // reversed. A fast validator must still honor arbitrary stable IDs.
    let vertices: Vec<Value> = (0..vertex_count)
        .rev()
        .map(|index| {
            let x = (index % width) as f32 / side as f32 * 20.0 - 10.0;
            let y = (index / width) as f32 / side as f32 * 20.0 - 10.0;
            json!({"id": sparse_vertex_id(index), "position": [x, y, 0.0]})
        })
        .collect();
    let faces: Vec<Value> = (0..face_count)
        .rev()
        .map(|index| {
            let a = (index / side) * width + index % side;
            json!({
                "id": sparse_vertex_id(vertex_count + index),
                "vertices": [
                    sparse_vertex_id(a), sparse_vertex_id(a + 1),
                    sparse_vertex_id(a + width + 1), sparse_vertex_id(a + width)
                ]
            })
        })
        .collect();
    let next_component_id = sparse_vertex_id(vertex_count + face_count);
    let center = ComponentId(sparse_vertex_id((side / 2) * width + side / 2));
    let mut seed = Scene::default();
    seed.execute(Command::CreateCube {
        name: "Dense single mesh".into(),
        size: 2.0,
    })
    .unwrap();
    let mut document = serde_json::to_value(&seed).unwrap();
    document["contents"]["objects"]["1"]["mesh"] = json!({
        "name": "Sparse reversed quad grid",
        "vertices": vertices,
        "faces": faces,
        "next_component_id": next_component_id,
    });
    document["contents"]["selection"] = json!({
        "active_object": 1, "vertices": [center.0], "edges": [], "faces": []
    });
    document["component_watermarks"]["1"] = json!(next_component_id);
    let scene: Scene = serde_json::from_value(document).unwrap();
    // Fixture setup validates both evaluator branches outside the timed path.
    scene.validate().unwrap();
    assert!(!scene.can_undo());
    assert!(!scene.can_redo());
    (scene, center)
}

fn milliseconds<T>(operation: impl FnOnce() -> T) -> (f64, T) {
    let started = Instant::now();
    let value = operation();
    (started.elapsed().as_secs_f64() * 1000.0, value)
}

fn stats(samples: &[f64]) -> Value {
    let mut ordered = samples.to_vec();
    ordered.sort_by(f64::total_cmp);
    let middle = ordered.len() / 2;
    let median = if ordered.len() % 2 == 0 {
        (ordered[middle - 1] + ordered[middle]) * 0.5
    } else {
        ordered[middle]
    };
    let p95_index = (0.95 * ordered.len() as f64).ceil() as usize - 1;
    json!({
        "samples_ms": samples,
        "median_ms": median,
        "p95_ms": ordered[p95_index],
        "min_ms": ordered[0],
        "max_ms": ordered[ordered.len() - 1],
    })
}

fn assert_grid_stats(stats: &MeshStats, side: usize) {
    assert_eq!(stats.vertices, (side + 1).pow(2));
    assert_eq!(stats.faces, side.pow(2));
    assert_eq!(stats.triangles, side.pow(2) * 2);
    assert_eq!(stats.edges, side * (side + 1) * 2);
    assert_eq!(stats.boundary_edges, side * 4);
}

fn stage_stats(stages: &[ExecutionStageTimings]) -> Value {
    let values =
        |read: fn(&ExecutionStageTimings) -> f64| stages.iter().map(read).collect::<Vec<_>>();
    json!({
        "candidate_clone": stats(&values(|stage| stage.candidate_clone_ms)),
        "candidate_apply": stats(&values(|stage| stage.candidate_apply_ms)),
        "candidate_validate": stats(&values(|stage| stage.candidate_validate_ms)),
        "pre_content_digest": stats(&values(|stage| stage.pre_content_digest_ms)),
        "pre_state_digest": stats(&values(|stage| stage.pre_state_digest_ms)),
        "post_content_digest": stats(&values(|stage| stage.post_content_digest_ms)),
        "post_state_digest": stats(&values(|stage| stage.post_state_digest_ms)),
        "journal_base_capture": stats(&values(|stage| stage.journal_base_capture_ms)),
        "history_swap": stats(&values(|stage| stage.history_swap_ms)),
        "journal_append": stats(&values(|stage| stage.journal_append_ms)),
        "transaction_id": stats(&values(|stage| stage.transaction_id_ms)),
        "execution_response": stats(&values(|stage| stage.execution_response_ms)),
    })
}

fn edit(center: ComponentId) -> Command {
    Command::TransformComponents {
        object_id: ObjectId(1),
        targets: ComponentTargets {
            vertices: vec![center],
            ..Default::default()
        },
        transform: Transform {
            translation: [0.0, 0.0, 0.01],
            ..Default::default()
        },
        space: TransformSpace::Local,
        pivot: None,
    }
}

#[cfg(feature = "bench-internals")]
fn execute_for_benchmark(
    scene: &mut Scene,
    command: Command,
) -> ezee_core::Result<(Execution, ExecutionStageTimings)> {
    scene.execute_benchmark_stages(command)
}

#[cfg(not(feature = "bench-internals"))]
fn execute_for_benchmark(
    scene: &mut Scene,
    command: Command,
) -> ezee_core::Result<(Execution, ExecutionStageTimings)> {
    scene
        .execute(command)
        .map(|execution| (execution, ExecutionStageTimings::default()))
}

#[test]
#[ignore = "release-only single dense mesh benchmark; run --release --ignored --nocapture"]
fn single_dense_mesh_validation_summary_and_committed_edit() {
    assert!(!cfg!(debug_assertions), "run this benchmark with --release");
    let side = setting("EZEE_DENSE_MESH_BENCH_SIDE", 320, 4, 512);
    let repeats = setting("EZEE_DENSE_MESH_BENCH_SAMPLES", 3, 1, 10);
    let output = env::var_os("EZEE_DENSE_MESH_BENCH_OUTPUT").map(PathBuf::from);
    assert!(
        output.as_ref().is_none_or(|path| !path.exists()),
        "benchmark output must not already exist"
    );
    let (mut scene, center) = dense_scene(side);
    let original_mesh = scene.object(ObjectId(1)).unwrap().mesh.clone();
    let original_selection = scene.selection().clone();
    let original_digest = scene.digest().unwrap();
    let original_position = original_mesh.vertex(center).unwrap().position;
    let mut validation_ms = Vec::new();
    let mut summary_ms = Vec::new();
    let mut kernel_ms = Vec::new();
    let mut command_ms = Vec::new();
    let mut undo_ms = Vec::new();
    let mut execute_stages = Vec::new();
    for _ in 0..repeats {
        let (elapsed, result) = milliseconds(|| original_mesh.validate_renderable());
        assert_grid_stats(&result.unwrap(), side);
        validation_ms.push(elapsed);
        let (elapsed, result) = milliseconds(|| {
            scene.compact_summary(&SceneSummaryParams {
                target: SceneSnapshotTarget::Source,
                ..Default::default()
            })
        });
        let summary = result.unwrap();
        assert_grid_stats(&summary.mesh, side);
        assert_eq!(summary.object_count, 1);
        assert_eq!(summary.digest, original_digest);
        summary_ms.push(elapsed);

        // Clone/setup is outside the object-only kernel timing. The public
        // Object method still validates its final mesh; this is not a raw
        // arithmetic-only vertex-loop measurement.
        let mut object = scene.object(ObjectId(1)).unwrap().clone();
        let Command::TransformComponents {
            targets,
            transform,
            space,
            pivot,
            ..
        } = edit(center)
        else {
            unreachable!()
        };
        let (elapsed, result) =
            milliseconds(|| object.transform_components(&targets, &transform, space, pivot, 0.0));
        let (vertices, faces, _) = result.unwrap();
        assert_eq!(vertices, vec![center]);
        assert_eq!(faces.len(), 4);
        kernel_ms.push(elapsed);

        let before_revision = scene.revision;
        let (elapsed, result) = milliseconds(|| execute_for_benchmark(&mut scene, edit(center)));
        let (execution, stages) = result.unwrap();
        assert_eq!(execution.revision, before_revision + 1);
        execute_stages.push(stages);
        command_ms.push(elapsed);
        assert_eq!(scene.revision, before_revision + 1);
        assert!(scene.can_undo());
        assert!(!scene.can_redo());
        let edited_mesh = &scene.object(ObjectId(1)).unwrap().mesh;
        assert_eq!(edited_mesh.faces, original_mesh.faces);
        assert_eq!(edited_mesh.vertices.len(), original_mesh.vertices.len());
        assert_eq!(scene.selection(), &original_selection);
        for (actual, expected) in edited_mesh.vertices.iter().zip(&original_mesh.vertices) {
            assert_eq!(actual.id, expected.id);
            if actual.id == center {
                assert_eq!(actual.position[0], original_position[0]);
                assert_eq!(actual.position[1], original_position[1]);
                assert!((actual.position[2] - original_position[2] - 0.01).abs() < 1.0e-6);
            } else {
                assert_eq!(actual.position, expected.position);
            }
        }
        assert_ne!(scene.digest().unwrap(), original_digest);
        let (elapsed, result) = milliseconds(|| scene.undo());
        result.unwrap();
        undo_ms.push(elapsed);
        assert_eq!(scene.revision, before_revision + 2);
        assert!(!scene.can_undo());
        assert!(scene.can_redo());
        assert_eq!(scene.object(ObjectId(1)).unwrap().mesh, original_mesh);
        assert_eq!(scene.selection(), &original_selection);
        assert_eq!(scene.digest().unwrap(), original_digest);
    }

    let saved = tempfile::tempdir().unwrap();
    let project_path = saved.path().join("single-dense-mesh.ezee");
    scene.save_new(&project_path).unwrap();
    let reopened = Scene::open(&project_path).unwrap();
    assert_eq!(reopened.digest().unwrap(), original_digest);
    assert_eq!(reopened.object(ObjectId(1)).unwrap().mesh, original_mesh);
    assert_eq!(reopened.selection(), &original_selection);
    assert!(!reopened.can_undo());
    assert!(!reopened.can_redo());
    let measurement = stats(&command_ms);
    let median_edit_ms = measurement["median_ms"].as_f64().unwrap();
    let result = json!({
        "benchmark": "single_dense_mesh_validation_summary_committed_edit",
        "timestamp_unix_seconds": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs(),
        "configuration": "release",
        "app_version": env!("CARGO_PKG_VERSION"),
        "test_executable": env::current_exe().unwrap(),
        "host": {
            "os": env::consts::OS, "arch": env::consts::ARCH,
            "processor": env::var("PROCESSOR_IDENTIFIER").ok(),
            "machine_label": env::var("EZEE_DENSE_MESH_BENCH_HOST").ok(),
            "build_context": env::var("EZEE_DENSE_MESH_BENCH_BUILD").ok(),
        },
        "fixture": {
            "side": side, "objects": 1, "vertices": (side + 1).pow(2),
            "faces": side.pow(2), "triangles": side.pow(2) * 2,
            "edges": side * (side + 1) * 2, "boundary_edges": side * 4,
            "sparse_ids": true, "reversed_vertex_and_face_order": true,
            "center_vertex_id": center, "selected_vertex_count": 1,
            "single_mesh_100k_vertex_scale_met": (side + 1).pow(2) >= 100_000,
        },
        "measurements": {
            "mesh_validate_renderable": stats(&validation_ms),
            "source_compact_summary": stats(&summary_ms),
            "object_transform_components_including_mesh_validation": stats(&kernel_ms),
            "scene_execute_transform_components": measurement,
            "scene_execute_stage_timings": stage_stats(&execute_stages),
            "scene_undo": stats(&undo_ms),
        },
        "stage_probe": {
            "enabled": cfg!(feature = "bench-internals"),
            "feature": "bench-internals",
            "scope": "candidate clone/apply/validate, content/state digests, journal base/history swap/append, transaction ID, and execution response",
        },
        "roadmap_common_edit_budget": {
            "target_ms": 100.0,
            "single_mesh_scale_met": (side + 1).pow(2) >= 100_000,
            "observed_command_median_ms": median_edit_ms,
            "median_under_100ms": median_edit_ms < 100.0,
            "measured_operation_all_samples_under_100ms": (side + 1).pow(2) >= 100_000 && command_ms.iter().all(|ms| *ms < 100.0),
            "broad_roadmap_gate_complete": false,
            "scope": "one selected interior vertex translated by local z=0.01; native preview latency and other common edits remain unmeasured",
        },
        "correctness": {
            "exact_topology_and_unselected_positions_preserved": true,
            "selection_preserved": true,
            "undo_restores_exact_mesh_and_digest": true,
            "save_reopen_exact_mesh_selection_digest": true,
            "history_is_session_local": true,
            "saved_project_bytes": std::fs::metadata(&project_path).unwrap().len(),
            "temporary_saved_fixture_retained": false,
        },
        "notes": [
            "Raw samples include the first measured operation; no samples are discarded.",
            "Fixture validation/evaluator setup, assertions, and between-sample object cloning are outside timed operations.",
            "Committed command timing includes validation, transaction/history, journal, and digest work; it excludes Python/RPC and native UI.",
            "Nearest-rank p95 equals maximum with three samples; no portable latency threshold is asserted by this ignored test.",
            "The dense source mesh becomes nonplanar around the edited vertex and is checked through the public renderable mesh contract.",
        ],
    });
    let encoded = serde_json::to_vec_pretty(&result).unwrap();
    if let Some(path) = output {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        file.write_all(&encoded).unwrap();
        file.write_all(b"\n").unwrap();
    }
    eprintln!("{}", String::from_utf8(encoded).unwrap());
}
