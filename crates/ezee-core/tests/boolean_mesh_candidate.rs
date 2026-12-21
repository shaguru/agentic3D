use ezee_core::{
    general_boolean_mesh_candidate, general_boolean_mesh_candidate_with_cancellation,
    GeneralBooleanMeshCandidate, GeneralBooleanMeshCandidateLimits, GeneralBooleanResultOperation,
    Mesh,
};
use serde_json::json;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn tetrahedron(offset: f32) -> Mesh {
    let positions = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name":"mesh candidate allocator fixture",
        "vertices":positions.iter().enumerate().map(|(index,position)|json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces":faces.iter().enumerate().map(|(index,vertices)|json!({"id":index+5,"vertices":vertices})).collect::<Vec<_>>(),
        "next_component_id":9
    })).unwrap()
}

fn run(left: &Mesh, right: &Mesh) -> GeneralBooleanMeshCandidate {
    general_boolean_mesh_candidate(
        left,
        right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap()
}

fn with_allocator(mesh: &Mesh, next: u64) -> Mesh {
    let mut document = serde_json::to_value(mesh).unwrap();
    document["next_component_id"] = next.into();
    serde_json::from_value(document).unwrap()
}

#[test]
fn disposable_mesh_allocator_allows_exact_capacity_and_rejects_exhaustion_atomically() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let baseline = run(&left, &right);
    let count = (baseline.mesh.vertices.len() + baseline.mesh.faces.len()) as u64;
    let exact_left = with_allocator(&left, u64::MAX - count);
    let before = serde_json::to_vec(&(&exact_left, &right)).unwrap();
    let exact = run(&exact_left, &right);
    assert_eq!(exact.allocation.next_component_id, u64::MAX);
    assert_eq!(exact.allocation.face_ids.last().unwrap().0, u64::MAX - 1);
    assert_eq!(exact.mesh.validate().unwrap().boundary_edges, 0);
    assert_eq!(serde_json::to_vec(&(&exact_left, &right)).unwrap(), before);

    let exhausted = with_allocator(&left, u64::MAX - count + 1);
    let before = serde_json::to_vec(&(&exhausted, &right)).unwrap();
    let error = general_boolean_mesh_candidate(
        &exhausted,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("component ID space exhausted"));
    assert_eq!(serde_json::to_vec(&(&exhausted, &right)).unwrap(), before);
}

#[test]
fn candidate_weighted_byte_cap_is_exact_and_failures_leave_sources_unchanged() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let baseline = run(&left, &right);
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let mut limits = GeneralBooleanMeshCandidateLimits {
        max_geometry_bytes: baseline.geometry_bytes,
        ..Default::default()
    };
    general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .unwrap();
    limits.max_geometry_bytes -= 1;
    let error = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .unwrap_err();
    assert!(error.to_string().contains("geometry-byte limit"));
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}

#[test]
fn candidate_pre_cancel_and_policy_mismatch_do_not_allocate_in_sources() {
    let left = tetrahedron(0.0);
    let right = tetrahedron(0.25);
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let error = general_boolean_mesh_candidate_with_cancellation(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        GeneralBooleanMeshCandidateLimits::default(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    let mut limits = GeneralBooleanMeshCandidateLimits::default();
    limits.output.result.max_output_vertices -= 1;
    let error = general_boolean_mesh_candidate(
        &left,
        &right,
        GeneralBooleanResultOperation::Difference,
        limits,
    )
    .unwrap_err();
    assert!(error.to_string().contains("revalidation limits must match"));
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
}

#[test]
fn candidate_storage_reorder_replays_mesh_provenance_and_allocation_bytes() {
    let mut left = tetrahedron(0.0);
    let mut right = tetrahedron(0.25);
    let expected = run(&left, &right);
    left.vertices.reverse();
    left.faces.reverse();
    right.vertices.reverse();
    right.faces.reverse();
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let actual = run(&left, &right);
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    assert!(actual.complete && actual.binary32_candidate_checked);
    assert!(!actual.output_geometry_qualified);
    assert!(actual.represented_solid.complete);
    assert!(
        actual
            .represented_solid
            .source_audit
            .no_self_intersections_found
    );
}

fn process_records(reorder: bool) -> Vec<u8> {
    let mut left = tetrahedron(0.0);
    let mut right = tetrahedron(0.25);
    if reorder {
        left.vertices.reverse();
        left.faces.reverse();
        right.vertices.reverse();
        right.faces.reverse();
    }
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let candidates = [
        GeneralBooleanResultOperation::Union,
        GeneralBooleanResultOperation::Intersection,
        GeneralBooleanResultOperation::Difference,
    ]
    .map(|operation| {
        general_boolean_mesh_candidate(
            &left,
            &right,
            operation,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .unwrap()
    });
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    serde_json::to_vec(&candidates).unwrap()
}

#[test]
fn candidates_replay_all_diagnostics_and_ids_across_fresh_processes() {
    const OUTPUT_ENV: &str = "EZEE_MESH_CANDIDATE_REPLAY_OUTPUT";
    const REORDER_ENV: &str = "EZEE_MESH_CANDIDATE_REPLAY_REORDER";
    const TEST_NAME: &str = "candidates_replay_all_diagnostics_and_ids_across_fresh_processes";
    if let Some(path) = std::env::var_os(OUTPUT_ENV) {
        std::fs::write(
            path,
            process_records(std::env::var(REORDER_ENV).unwrap() == "true"),
        )
        .unwrap();
        return;
    }
    let expected = process_records(false);
    let directory = tempfile::tempdir().unwrap();
    for reorder in [false, true] {
        let path = directory.path().join(format!("candidate-{reorder}.json"));
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", TEST_NAME, "--test-threads=1"])
            .env(OUTPUT_ENV, &path)
            .env(REORDER_ENV, reorder.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().unwrap();
        let started = Instant::now();
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if started.elapsed() > Duration::from_secs(30) {
                child.kill().unwrap();
                let output = child.wait_with_output().unwrap();
                panic!(
                    "candidate replay timed out: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let actual = std::fs::read(path).unwrap();
        assert!(actual.len() < 8 * 1024 * 1024);
        assert_eq!(
            actual, expected,
            "fresh-process candidate replay, reorder={reorder}"
        );
    }
}
