//! Byte-level G2 replay across independent processes and source storage order.

use ezee_core::{
    general_boolean_fragment_ledger, GeneralBooleanEventLimits, GeneralBooleanFragmentLimits,
    GeneralBooleanLimits, Mesh,
};
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const OUTPUT_ENV: &str = "EZEE_FRAGMENT_REPLAY_TEST_OUTPUT";
const REORDER_ENV: &str = "EZEE_FRAGMENT_REPLAY_TEST_REORDER";
const TEST_NAME: &str = "fragment_diagnostics_replay_byte_for_byte_across_fresh_processes";

fn tetrahedron(offset: f32) -> Mesh {
    let positions = [
        [offset, offset, offset],
        [offset + 2.0, offset, offset],
        [offset, offset + 2.0, offset],
        [offset, offset, offset + 2.0],
    ];
    let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
    serde_json::from_value(json!({
        "name":"process-replay-tetrahedron",
        "vertices": positions.iter().enumerate().map(|(index, position)| json!({"id":index+1,"position":position})).collect::<Vec<_>>(),
        "faces":faces.iter().enumerate().map(|(index,corners)| json!({"id":index+5,"vertices":corners,"material_slot":index})).collect::<Vec<_>>(),
        "uv0":{}, "corner_normals":{}, "next_component_id":9
    })).unwrap()
}

fn outcome(mut left: Mesh, mut right: Mesh, reorder: bool) -> Value {
    if reorder {
        left.vertices.reverse();
        left.faces.reverse();
        right.vertices.reverse();
        right.faces.reverse();
    }
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let result = general_boolean_fragment_ledger(
        &left,
        &right,
        GeneralBooleanLimits::default(),
        GeneralBooleanEventLimits::default(),
        GeneralBooleanFragmentLimits::default(),
    );
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    match result {
        Ok(ledger) => json!({"accepted":true,"ledger":ledger}),
        Err(error) => json!({"accepted":false,"error":error.to_string()}),
    }
}

fn records(reorder: bool) -> Vec<u8> {
    let mut attributed = tetrahedron(0.0);
    for face in &attributed.faces {
        attributed.uv0.insert(
            face.id,
            vec![[0.0, face.id.0 as f32], [0.3, 0.1], [1.0, 2.0]],
        );
    }
    let left = Mesh::cube("process-replay-left", 2.0).unwrap();
    let mut right = Mesh::cube("process-replay-right", 2.0).unwrap();
    for vertex in &mut right.vertices {
        for (axis, shift) in [0.8, 0.4, 0.2].into_iter().enumerate() {
            vertex.position[axis] += shift;
        }
    }
    let cases = [
        outcome(attributed, tetrahedron(0.35), reorder),
        outcome(left.clone(), right, reorder),
        outcome(left.clone(), left, reorder),
    ];
    assert_eq!(cases[0]["accepted"], true);
    assert_eq!(cases[1]["accepted"], true);
    assert_eq!(cases[2]["accepted"], false);
    serde_json::to_vec(&cases).unwrap()
}

#[test]
fn fragment_diagnostics_replay_byte_for_byte_across_fresh_processes() {
    // The same exact test name is a child-only emitter when its parent supplies
    // a private output path. Ordinary test discovery exercises the parent.
    if let Some(output) = std::env::var_os(OUTPUT_ENV) {
        let reorder = std::env::var(REORDER_ENV).unwrap() == "true";
        std::fs::write(output, records(reorder)).unwrap();
        return;
    }

    let expected = records(false);
    let directory = tempfile::tempdir().unwrap();
    for reorder in [false, true] {
        let output_path = directory.path().join(format!("replay-{reorder}.json"));
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", TEST_NAME, "--test-threads=1"])
            .env(OUTPUT_ENV, &output_path)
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
                    "fragment replay child timed out: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "child failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let actual = std::fs::read(output_path).unwrap();
        assert!(actual.len() < 8 * 1024 * 1024);
        assert_eq!(actual, expected, "fresh-process replay, reorder={reorder}");
    }
}
