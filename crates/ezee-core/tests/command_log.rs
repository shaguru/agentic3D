use ezee_core::{Command, CommandLogFile, CommandOrigin, ComponentId, EzeeError, ObjectId, Scene};
use serde_json::{json, Value};

fn value(scene: &Scene) -> Value {
    serde_json::to_value(scene).unwrap()
}
fn journal(scene: &Scene) -> Value {
    serde_json::to_value(scene.command_log_file().unwrap()).unwrap()
}
fn cube(scene: &mut Scene) {
    scene
        .execute(Command::CreateCube {
            name: "Journal cube".into(),
            size: 2.0,
        })
        .unwrap();
}

#[test]
fn executions_include_transaction_identity_changed_ids_and_warnings() {
    let mut scene = Scene::default();
    let created = scene
        .execute(Command::CreateCube {
            name: "Transaction cube".into(),
            size: 2.0,
        })
        .unwrap();
    assert_eq!(created.changed_ids, vec![ObjectId(1)]);
    assert_eq!(created.warnings, Vec::<String>::new());
    assert_eq!(created.transaction_id.len(), 64);
    assert!(created
        .transaction_id
        .chars()
        .all(|c| c.is_ascii_hexdigit()));

    let preview = scene
        .execute_batch_from(
            scene.project_id,
            scene.revision,
            vec![Command::Rename {
                object_id: ObjectId(1),
                name: "Preview".into(),
            }],
            true,
            CommandOrigin::new("test", "transaction-preview"),
        )
        .unwrap();
    assert!(preview.dry_run);
    assert_eq!(preview.changed_ids, vec![ObjectId(1)]);
    assert_eq!(preview.revision, scene.revision);
    assert_ne!(preview.transaction_id, created.transaction_id);
}

#[test]
fn session_log_replays_batches_undo_redo_branches_and_id_watermarks() {
    let base = Scene::default();
    let mut source = base.clone();
    cube(&mut source);
    source
        .execute(Command::Extrude {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            distance: 0.3,
        })
        .unwrap();
    let removed_cap = source.selection().faces[0];
    source.undo().unwrap();
    source.redo().unwrap();
    source.undo().unwrap();
    source
        .execute(Command::Extrude {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            distance: 0.2,
        })
        .unwrap();
    assert!(source.selection().faces[0] > removed_cap);
    source
        .execute_batch_from(
            source.project_id,
            source.revision,
            vec![
                Command::Rename {
                    object_id: ObjectId(1),
                    name: "Branch".into(),
                },
                Command::Duplicate {
                    object_id: ObjectId(1),
                },
            ],
            false,
            CommandOrigin::new("fixture", "branch-and-duplicate"),
        )
        .unwrap();
    source.undo().unwrap();
    let log = source.command_log_file().unwrap();
    let disk_log: CommandLogFile =
        serde_json::from_slice(&serde_json::to_vec(&log).unwrap()).unwrap();
    let mut reconstructed = disk_log.replay().unwrap();
    assert_eq!(value(&reconstructed), value(&source));
    assert_eq!(journal(&reconstructed), journal(&source));
    assert!(reconstructed.can_redo());
    source.redo().unwrap();
    reconstructed.redo().unwrap();
    assert_eq!(value(&source), value(&reconstructed));
    // Undo, branch, and allocate again: discarded object IDs must remain retired.
    source.undo().unwrap();
    reconstructed.undo().unwrap();
    for scene in [&mut source, &mut reconstructed] {
        cube(scene);
    }
    assert_eq!(source.selection().active_object, Some(ObjectId(3)));
    assert_eq!(value(&source), value(&reconstructed));
    assert_eq!(log.entries[6].origin.client, "fixture");
}

#[test]
fn replay_is_atomic_dry_run_preserves_live_revision_and_transactions_remain_undoable() {
    let base = Scene::default();
    let mut source = base.clone();
    cube(&mut source);
    source
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Replay".into(),
        })
        .unwrap();
    let log = source.command_log_file().unwrap();
    let mut target = base.clone();
    let before = journal(&target);
    let predicted = target.replay_command_log(&log, true).unwrap();
    assert_eq!(predicted.revision, base.revision);
    assert_eq!(predicted.digest, base.digest().unwrap());
    assert_eq!(predicted.predicted_revision, source.revision);
    assert_eq!(predicted.predicted_digest, source.digest().unwrap());
    assert_eq!(journal(&target), before);
    let committed = target.replay_command_log(&log, false).unwrap();
    assert_eq!(committed.revision, source.revision);
    assert_eq!(value(&target), value(&source));
    let live = journal(&target);
    assert!(target.replay_command_log(&log, false).is_err());
    assert_eq!(journal(&target), live);
    target.undo().unwrap();
    assert_eq!(target.object(ObjectId(1)).unwrap().name, "Journal cube");
    target.undo().unwrap();
    assert!(target.objects().is_empty());
}

#[test]
fn malformed_versions_states_sequences_operations_and_results_never_commit() {
    let base = Scene::default();
    let mut source = base.clone();
    cube(&mut source);
    let original = journal(&source);
    let corruptions = [
        ("/format", json!("other")),
        ("/version", json!(99)),
        ("/application_version", json!("future")),
        ("/project_schema_version", json!(99)),
        ("/command_registry_version", json!(99)),
        ("/base/next_object_id", json!(42)),
        ("/entries/0/sequence", json!(1)),
        ("/entries/0/revision_after", json!(2)),
        ("/entries/0/digest_before", json!("bad")),
        ("/entries/0/digest_after", json!("bad")),
        ("/entries/0/state_before", json!("bad")),
        ("/entries/0/state_after", json!("bad")),
        ("/entries/0/operation", json!({"type":"redo"})),
        ("/entries/0/operation/commands/0/args/size", json!(-1)),
        ("/entries/0/origin/client", json!("")),
        ("/final_revision", json!(9)),
        ("/final_digest", json!("bad")),
        ("/final_state", json!("bad")),
        ("/entries", json!([])),
    ];
    for (path, replacement) in corruptions {
        let mut changed = original.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let log = serde_json::from_value(changed).unwrap();
        let mut target = base.clone();
        let before = journal(&target);
        assert!(target.replay_command_log(&log, false).is_err(), "{path}");
        assert_eq!(journal(&target), before, "{path}");
    }
    let log = source.command_log_file().unwrap();
    let mut wrong_project = Scene::default();
    assert!(wrong_project.replay_command_log(&log, false).is_err());
    assert_eq!(wrong_project.revision, 0);
}

#[test]
fn rejected_commands_dry_runs_stale_writes_and_empty_history_leave_no_events() {
    let mut scene = Scene::default();
    let empty = journal(&scene);
    assert!(scene.undo().is_err());
    assert!(scene.redo().is_err());
    assert_eq!(journal(&scene), empty);
    cube(&mut scene);
    let before = journal(&scene);
    scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![Command::Duplicate {
                object_id: ObjectId(1),
            }],
            true,
        )
        .unwrap();
    assert!(scene
        .execute_batch(scene.project_id, 0, vec![Command::ClearSelection], false)
        .is_err());
    assert!(scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![
                Command::Duplicate {
                    object_id: ObjectId(1)
                },
                Command::Delete {
                    object_id: ObjectId(999)
                },
            ],
            false
        )
        .is_err());
    assert!(scene
        .execute_batch_from(
            scene.project_id,
            scene.revision,
            vec![Command::ClearSelection],
            false,
            CommandOrigin::new("bad\nclient", "action")
        )
        .is_err());
    assert_eq!(journal(&scene), before);
}

#[test]
fn exports_are_atomic_preserve_files_and_reopened_projects_start_new_journals() {
    let folder = tempfile::tempdir().unwrap();
    let log_path = folder.path().join("session.json");
    let project = folder.path().join("scene.ezee");
    let mut source = Scene::default();
    cube(&mut source);
    source.save_command_log(&log_path, false).unwrap();
    let first = std::fs::read(&log_path).unwrap();
    source
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "Saved".into(),
        })
        .unwrap();
    assert!(source.save_command_log(&log_path, false).is_err());
    assert_eq!(std::fs::read(&log_path).unwrap(), first);
    source.save_command_log(&log_path, true).unwrap();
    assert_ne!(std::fs::read(&log_path).unwrap(), first);
    source.save_as(&project).unwrap();
    assert!(
        serde_json::from_slice::<Value>(&std::fs::read(&project).unwrap())
            .unwrap()
            .get("command_log")
            .is_none()
    );
    let mut reopened = Scene::open(&project).unwrap();
    let empty = reopened.command_log_file().unwrap();
    assert!(empty.entries.is_empty());
    assert_eq!(value(&empty.replay().unwrap()), value(&reopened));
    reopened
        .execute(Command::Rename {
            object_id: ObjectId(1),
            name: "New session".into(),
        })
        .unwrap();
    let log = reopened.command_log_file().unwrap();
    let mut target = Scene::open(&project).unwrap();
    target.replay_command_log(&log, false).unwrap();
    assert_eq!(target.project_path(), reopened.project_path());
    assert_eq!(value(&target), value(&reopened));
    assert!(matches!(
        target.replay_command_log(&log, false),
        Err(EzeeError::CommandLog(_))
    ));
}

#[test]
fn replay_respects_the_bounded_undo_stack_and_keeps_the_complete_session_journal() {
    let mut scene = Scene::default();
    cube(&mut scene);
    for index in 0..202 {
        scene
            .execute(Command::Rename {
                object_id: ObjectId(1),
                name: format!("Edit {index}"),
            })
            .unwrap();
    }
    for _ in 0..200 {
        scene.undo().unwrap();
    }
    assert!(!scene.can_undo());
    let log = scene.command_log_file().unwrap();
    assert_eq!(log.entries.len(), 403);
    let mut replayed = log.replay().unwrap();
    assert_eq!(value(&replayed), value(&scene));
    assert!(!replayed.can_undo());
    for _ in 0..200 {
        replayed.redo().unwrap();
        scene.redo().unwrap();
    }
    assert_eq!(value(&replayed), value(&scene));
}
