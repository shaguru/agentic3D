use ezee_core::{Command, Scene};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command as Process};

fn cli(path: &Path, command: &str, options: &[&str]) -> std::process::Output {
    Process::new(env!("CARGO_BIN_EXE_ezee"))
        .arg(command)
        .arg(path)
        .args(options)
        .output()
        .expect("start CLI")
}

fn result(output: std::process::Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON output")
}

#[test]
fn summary_and_snapshot_match_core_without_touching_project() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("agent scene.ezee");
    let mut scene = Scene::default();
    for name in ["First", "Second"] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size: 2.0,
            })
            .unwrap();
    }
    scene.save(&path).unwrap();
    let before = fs::read(&path).unwrap();

    let summary_options = [
        "--max-objects",
        "1",
        "--target",
        "source",
        "--frame",
        "12.5",
        "--json",
    ];
    let summary = result(cli(&path, "summary", &summary_options));
    let expected = scene
        .compact_summary(
            &serde_json::from_value(json!({
                "max_objects":1,"target":"source","frame":12.5
            }))
            .unwrap(),
        )
        .unwrap();
    assert_eq!(summary, serde_json::to_value(expected).unwrap());
    assert_eq!(summary["matching_object_count"], 2);
    assert_eq!(summary["omitted_object_count"], 1);

    let snapshot_options = [
        "--object-id",
        "1",
        "--object-id",
        "2",
        "--target",
        "source",
        "--max-objects",
        "1",
        "--max-vertices",
        "4",
        "--max-edges",
        "3",
    ];
    let snapshot = result(cli(&path, "snapshot", &snapshot_options));
    let expected = scene
        .wireframe_snapshot(
            &serde_json::from_value(json!({
                "object_ids":[1,2],"target":"source","max_objects":1,"max_vertices":4,"max_edges":3
            }))
            .unwrap(),
        )
        .unwrap();
    assert_eq!(snapshot, serde_json::to_value(expected).unwrap());
    assert_eq!(snapshot, result(cli(&path, "snapshot", &snapshot_options)));
    assert!(snapshot["returned_vertices"].as_u64().unwrap() <= 4);
    assert!(snapshot["returned_edges"].as_u64().unwrap() <= 3);
    assert_eq!(before, fs::read(&path).unwrap());
    assert!(!path.with_extension("ezee.bak").exists());
}

#[test]
fn invalid_cli_options_fail_atomically_with_structured_errors() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("scene.ezee");
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.0,
        })
        .unwrap();
    scene.save(&path).unwrap();
    let before = fs::read(&path).unwrap();
    for (command, options) in [
        ("summary", vec!["--target", "invalid"]),
        ("summary", vec!["--max-vertices", "1"]),
        ("snapshot", vec!["--frame", "NaN"]),
        ("snapshot", vec!["--frame", "inf"]),
        ("snapshot", vec!["--frame"]),
        ("snapshot", vec!["--max-edges", "-1"]),
        ("snapshot", vec!["--max-vertices", "32769"]),
        ("snapshot", vec!["--max-objects", "0"]),
        ("snapshot", vec!["--object-id", "0"]),
        ("snapshot", vec!["--target", "source", "--target", "render"]),
        ("snapshot", vec!["--surprise"]),
    ] {
        let output = cli(&path, command, &options);
        assert!(!output.status.success(), "{command} {options:?}");
        assert!(output.stdout.is_empty());
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["code"], "invalid_argument", "{error}");
        assert_eq!(before, fs::read(&path).unwrap());
    }
}
