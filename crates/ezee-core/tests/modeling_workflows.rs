//! Plain command-array acceptance fixtures for the three human/agent modeling workflows.
use ezee_core::{Command, EvaluationTarget, ObjectId, Scene};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const FIXTURE_IDS: [&str; 3] = ["beveled-prop", "handle", "chair"];

fn fixture_commands(id: &str) -> &'static str {
    match id {
        "beveled-prop" => include_str!("../../../examples/modeling-fixtures/beveled-prop.json"),
        "handle" => include_str!("../../../examples/modeling-fixtures/handle.json"),
        "chair" => include_str!("../../../examples/modeling-fixtures/chair.json"),
        _ => panic!("unknown fixture {id}"),
    }
}

fn metadata() -> Value {
    serde_json::from_str(include_str!(
        "../../../examples/modeling-fixtures/metadata.json"
    ))
    .expect("fixture metadata is valid JSON")
}

fn stats(mesh: &ezee_core::Mesh) -> Value {
    let stats = mesh.validate_renderable().unwrap();
    json!({
        "vertices": stats.vertices,
        "edges": stats.edges,
        "faces": stats.faces,
        "triangles": stats.triangles,
        "boundary_edges": stats.boundary_edges,
    })
}

fn checkpoint_map(record: &Value) -> BTreeMap<usize, &Value> {
    record["checkpoints"]
        .as_array()
        .expect("fixture checkpoints")
        .iter()
        .map(|checkpoint| {
            (
                checkpoint["after_command"].as_u64().unwrap() as usize,
                checkpoint,
            )
        })
        .collect()
}

fn run_fixture(id: &str) -> (Scene, Value) {
    let metadata = metadata();
    let record = metadata["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["id"] == id)
        .unwrap_or_else(|| panic!("missing metadata for {id}"));
    let commands: Vec<Command> = serde_json::from_str(fixture_commands(id)).unwrap();
    assert_eq!(record["commands"].as_str().unwrap(), format!("{id}.json"));
    let checkpoints = checkpoint_map(record);
    let mut scene = Scene::default();
    for (index, command) in commands.into_iter().enumerate() {
        let name = command.name();
        scene
            .execute(command)
            .unwrap_or_else(|error| panic!("{id} command {} ({name}) failed: {error}", index + 1));
        if let Some(checkpoint) = checkpoints.get(&(index + 1)) {
            let object_id = ObjectId(checkpoint["object_id"].as_u64().unwrap());
            let object = scene.object(object_id).unwrap();
            let evaluated = object
                .evaluate_at(EvaluationTarget::Viewport, scene.current_frame)
                .unwrap();
            assert_eq!(
                scene.digest().unwrap(),
                checkpoint["expected"]["digest"],
                "{id} checkpoint {} digest",
                index + 1
            );
            assert_eq!(
                stats(&object.mesh),
                checkpoint["expected"]["source_stats"],
                "{id} checkpoint {} source stats",
                index + 1
            );
            assert_eq!(
                stats(&evaluated),
                checkpoint["expected"]["evaluated_stats"],
                "{id} checkpoint {} evaluated stats",
                index + 1
            );
        }
    }
    assert_eq!(scene.digest().unwrap(), record["expected_digest"]);
    let object = scene.object(ObjectId(1)).unwrap();
    assert_eq!(stats(&object.mesh), record["expected_stats"]["source"]);
    assert_eq!(
        stats(
            &object
                .evaluate_at(EvaluationTarget::Viewport, scene.current_frame)
                .unwrap()
        ),
        record["expected_stats"]["evaluated"]
    );
    (scene, record.clone())
}

#[test]
fn modeling_fixtures_are_plain_arrays_with_frozen_prefix_contracts() {
    let document = metadata();
    assert_eq!(document["version"], 1);
    assert_eq!(
        document["fixtures"].as_array().unwrap().len(),
        FIXTURE_IDS.len()
    );
    for id in FIXTURE_IDS {
        let value: Value = serde_json::from_str(fixture_commands(id)).unwrap();
        let commands = value.as_array().unwrap();
        assert!(commands.len() >= 10, "{id} fixture is too short");
        assert!(commands.iter().all(|command| {
            command.is_object() && command["command"].is_string() && command["args"].is_object()
        }));
        let record = document["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|record| record["id"] == id)
            .unwrap();
        assert!(!record["description"].as_str().unwrap().is_empty());
        assert!(!record["known_limitations"].as_array().unwrap().is_empty());
        assert!(!record["human_steps"].as_array().unwrap().is_empty());
        let mut previous = 0;
        for checkpoint in record["checkpoints"].as_array().unwrap() {
            let prefix = checkpoint["after_command"].as_u64().unwrap() as usize;
            assert!(prefix > previous && prefix <= commands.len());
            assert_eq!(checkpoint["object_id"], 1);
            previous = prefix;
        }
        assert_eq!(
            record["checkpoints"].as_array().unwrap().last().unwrap()["after_command"],
            commands.len()
        );
    }
}

#[test]
fn modeling_fixtures_execute_with_expected_geometry_and_attributes() {
    for id in FIXTURE_IDS {
        let (scene, _) = run_fixture(id);
        let object = scene.object(ObjectId(1)).unwrap();
        assert!(object.modifiers.is_empty(), "{id} should stay source-mode");
        assert!(object.material.is_some(), "{id} has a material");
        assert_eq!(object.mesh.validate_renderable().unwrap().boundary_edges, 0);
        assert_eq!(scene.schema_version, 22);
        assert!(scene.current_frame.is_finite());
    }
}

#[test]
fn modeling_fixtures_survive_undo_redo_save_reopen_and_command_journal_replay() {
    for id in FIXTURE_IDS {
        let (mut scene, record) = run_fixture(id);
        let expected = scene.digest().unwrap();
        scene.undo().unwrap();
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), expected, "{id} undo/redo");
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(format!("{id}.ezee"));
        scene.save_as(&path).unwrap();
        let reopened = Scene::open(&path).unwrap();
        assert_eq!(reopened.digest().unwrap(), expected, "{id} save/reopen");
        let journal = scene.command_log_file().unwrap();
        let replayed = journal.replay().unwrap();
        assert_eq!(replayed.digest().unwrap(), expected, "{id} journal replay");
        assert_eq!(record["expected_digest"], expected);
    }
}
