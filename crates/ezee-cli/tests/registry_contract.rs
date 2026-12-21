use ezee_core::{action_registry, command_registry};
use serde_json::Value;
use std::process::Command;

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ezee"))
        .args(args)
        .output()
        .expect("start CLI")
}

fn json_output(args: &[&str]) -> Value {
    let output = cli(args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("CLI JSON output")
}

#[test]
fn help_anchors_discovery_to_the_generated_registries() {
    let output = cli(&["--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).expect("UTF-8 help");
    let expected = format!(
        "Generated registry: {} scene commands, {} native editor actions.",
        command_registry().len(),
        action_registry().len()
    );
    assert!(
        help.contains(&expected),
        "help did not contain {expected:?}"
    );
    assert!(help.contains("ezee registry --json"));
    assert!(help.contains("ezee commands [name] [--json]"));
    assert!(help.contains("ezee actions [name] [--json]"));
}

#[test]
fn combined_registry_exposes_schema_backed_command_and_action_contracts() {
    let registry = json_output(&["registry", "--json"]);
    assert_eq!(registry["version"], 1);
    assert_eq!(
        registry["counts"]["commands"].as_u64(),
        Some(command_registry().len() as u64)
    );
    assert_eq!(
        registry["counts"]["actions"].as_u64(),
        Some(action_registry().len() as u64)
    );
    assert_eq!(
        registry["counts"]["entries"].as_u64(),
        Some((command_registry().len() + action_registry().len()) as u64)
    );

    let entries = registry["entries"].as_array().expect("registry entries");
    assert_eq!(
        entries.len(),
        command_registry().len() + action_registry().len()
    );
    for entry in entries {
        assert!(entry["name"].is_string());
        assert!(entry["version"].is_u64());
        assert!(entry["docs"].is_string());
        assert!(entry["input_schema"].is_object());
        assert!(entry["output_schema"].is_object());
        assert!(entry["execution_method"].is_string());
        match entry["kind"].as_str() {
            Some("scene_command") => {
                assert_eq!(entry["execution_method"], "command.execute");
                assert!(entry["command_schema"].is_object());
                assert_eq!(entry["permissions"][0], "document.write");
                assert!(entry["result"].is_string());
            }
            Some("native_action") => {
                assert_eq!(entry["execution_method"], "native.action");
                assert_eq!(
                    entry["input_schema"]["required"].as_array().unwrap().len(),
                    3
                );
                assert!(entry["output_schema"]["required"].as_array().unwrap().len() >= 4);
            }
            other => panic!("unexpected registry kind: {other:?}"),
        }
    }
}

#[test]
fn named_command_and_action_queries_match_combined_registry_entries() {
    let combined = json_output(&["registry", "--json"]);
    let entries = combined["entries"].as_array().unwrap();
    let command = json_output(&["commands", "scene.create_cube", "--json"]);
    let action = json_output(&["actions", "ui.loop_cut", "--json"]);
    let command_entry = entries
        .iter()
        .find(|entry| entry["name"] == "scene.create_cube")
        .expect("scene.create_cube in combined registry");
    let action_entry = entries
        .iter()
        .find(|entry| entry["name"] == "ui.loop_cut")
        .expect("ui.loop_cut in combined registry");
    for field in [
        "name",
        "version",
        "input_schema",
        "command_schema",
        "output_schema",
        "result",
        "docs",
    ] {
        assert_eq!(
            command["commands"][0][field], command_entry[field],
            "command field {field} differs across discovery surfaces"
        );
    }
    assert_eq!(&action["actions"][0], action_entry);
}
