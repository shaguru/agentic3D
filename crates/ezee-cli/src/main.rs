use ezee_core::{protocol, Command, EzeeError, Scene};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    process::ExitCode,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};

fn usage() {
    // Keep the discovery counts tied to the same declarations used by the
    // command and native-action registries.  This avoids a stale, hand-edited
    // help claim when a new generated entry is added.
    let command_count = ezee_core::command_registry().len();
    let action_count = ezee_core::action_registry().len();
    println!(
        "Discovery: ezee registry [name] [--json], commands [name] [--json], or actions [name] [--json]\n"
    );
    println!(
        "EZEE 3D 0.1.0 — headless modeling core\n\n  ezee new <project.ezee>\n  ezee inspect <project.ezee>\n  ezee summary <project.ezee> [--object-id N ...] [--selected-only] [--include-hidden] [--target source|viewport|render] [--frame N] [--max-objects N]\n  ezee snapshot <project.ezee> [summary options] [--max-vertices N] [--max-edges N]\n  ezee validate <project.ezee>\n  ezee diagnostics <project.ezee> [object-id]\n  ezee assets <project.ezee>\n  ezee render <project.ezee> <output.png|output.exr> [--frame N]\n  ezee render-range <project.ezee> <output-dir> [--start N --end N --step N] [--format png|exr] [--overwrite]\n  ezee export-gltf <project.ezee> <output.gltf|output.glb>\n  ezee run <project.ezee> <commands.json|-> [--dry-run]\n  ezee replay <journal.json|-> <new-project.ezee> [--dry-run]\n  ezee serve [project.ezee]\n  ezee schema\n  ezee compatibility [--json]\n  ezee commands [name] [--json]\n  ezee actions [name] [--json]\n  ezee import-gltf <input.gltf|input.glb> <output.ezee>\n  ezee import-obj <input.obj> <output.ezee> [--meters-per-unit N] [--up-axis x|y|z]\n  ezee diagnose-mesh <mesh.json> [--json]\n  ezee diagnostics <project.ezee> [object-id] [--json]\n\nRun ezee-app for the native UI. serve uses JSON-RPC 2.0 on stdio."
    );
    println!(
        "Generated registry: {command_count} scene commands, {action_count} native editor actions."
    );
    println!(
        "Use `ezee registry --json` for the combined schemas, permissions, and result contracts."
    );
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h" | "help") {
        usage();
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!(
                "{}",
                serde_json::to_string(&e.info()).expect("serializable error")
            );
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> ezee_core::Result<()> {
    match args[0].as_str() {
        "new" if args.len() == 2 => {
            if std::path::Path::new(&args[1]).exists() {
                return Err(EzeeError::InvalidArgument(
                    "project already exists; choose a new path".into(),
                ));
            }
            let mut scene = Scene::default();
            scene.execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })?;
            scene.save(&args[1])?;
            println!("{}", serde_json::to_string_pretty(&scene.summary()?)?);
        }
        "inspect" | "validate" if args.len() == 2 => {
            let scene = Scene::open(&args[1])?;
            scene.validate()?;
            if args[0] == "validate" {
                let assets = scene.load_assets();
                if let Some(issue) = assets
                    .diagnostics
                    .iter()
                    .find(|asset| asset.status != "ready")
                {
                    return Err(EzeeError::InvalidArgument(format!(
                        "texture {} for material {:?} is {}. Run `ezee assets` on this project for the full dependency report.",
                        issue.path, issue.material, issue.status,
                    )));
                }
            }
            println!("{}", serde_json::to_string_pretty(&scene.summary()?)?);
        }
        "summary" | "snapshot" if args.len() >= 2 => {
            let scene = Scene::open(&args[1])?;
            let snapshot = args[0] == "snapshot";
            let params = parse_snapshot_params(&args[2..], snapshot)?;
            let result = if snapshot {
                serde_json::to_value(scene.wireframe_snapshot(&serde_json::from_value(params)?)?)?
            } else {
                serde_json::to_value(scene.compact_summary(&serde_json::from_value(params)?)?)?
            };
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        "diagnostics" if (2..=4).contains(&args.len()) => {
            let scene = Scene::open(&args[1])?;
            let json_output = args.iter().skip(2).any(|arg| arg == "--json");
            let ids = args
                .iter()
                .skip(2)
                .filter(|arg| arg.as_str() != "--json")
                .collect::<Vec<_>>();
            if ids.len() > 1 {
                return Err(EzeeError::InvalidArgument(
                    "use diagnostics <project.ezee> [object-id] [--json]".into(),
                ));
            }
            let object_ids = if let Some(value) = ids.first() {
                vec![ezee_core::ObjectId(value.parse::<u64>().map_err(|_| {
                    EzeeError::InvalidArgument("object-id must be a positive integer".into())
                })?)]
            } else {
                scene.objects().keys().copied().collect()
            };
            let reports = object_ids
                .into_iter()
                .map(|id| scene.mesh_diagnostics(id, ezee_core::DiagnosticsTarget::Source, None))
                .collect::<ezee_core::Result<Vec<_>>>()?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&reports)?);
            } else {
                for report in reports {
                    println!("Object {}", report.object_id.unwrap().0);
                    print_diagnostics(&report.diagnostics);
                }
            }
        }
        "diagnose-mesh" if args.len() == 2 || (args.len() == 3 && args[2] == "--json") => {
            let mesh: ezee_core::Mesh = serde_json::from_slice(&fs::read(&args[1])?)?;
            let report = mesh.diagnostics();
            if args.len() == 3 {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_diagnostics(&report);
            }
        }
        "assets" if args.len() == 2 => {
            let scene = Scene::open(&args[1])?;
            println!(
                "{}",
                serde_json::to_string_pretty(&scene.load_assets().diagnostics)?
            );
        }
        "render" if args.len() == 3 || (args.len() == 5 && args[3] == "--frame") => {
            let scene = Scene::open(&args[1])?;
            let frame = if args.len() == 5 {
                args[4]
                    .parse::<f32>()
                    .map_err(|_| EzeeError::InvalidArgument("frame must be a number".into()))?
            } else {
                scene.current_frame
            };
            let metadata = ezee_core::render_to_path_at(
                &scene,
                &scene.render_settings,
                frame,
                std::path::Path::new(&args[2]),
                false,
                &ezee_core::RenderControl::default(),
            )?;
            println!("{}", serde_json::to_string(&metadata)?);
        }
        "render-range" if args.len() >= 3 => {
            let scene = Scene::open(&args[1])?;
            let output_dir = std::path::PathBuf::from(&args[2]);
            let mut start = scene.animation_settings.frame_start;
            let mut end = scene.animation_settings.frame_end;
            let mut step = 1.0_f32;
            let mut overwrite = false;
            let mut format = ezee_core::RenderOutputFormat::Png;
            let mut index = 3;
            while index < args.len() {
                match args[index].as_str() {
                    "--format" => {
                        format = match args.get(index + 1).map(String::as_str) {
                            Some("png") => ezee_core::RenderOutputFormat::Png,
                            Some("exr") => ezee_core::RenderOutputFormat::Exr,
                            _ => {
                                return Err(EzeeError::InvalidArgument(
                                    "render format must be png or exr".into(),
                                ))
                            }
                        };
                        index += 2;
                    }
                    "--start" | "--end" | "--step" => {
                        if index + 1 >= args.len() {
                            return Err(EzeeError::InvalidArgument(
                                "frame range option needs a number".into(),
                            ));
                        }
                        let value = args[index + 1].parse::<f32>().map_err(|_| {
                            EzeeError::InvalidArgument("frame range values must be numbers".into())
                        })?;
                        match args[index].as_str() {
                            "--start" => start = value,
                            "--end" => end = value,
                            _ => step = value,
                        }
                        index += 2;
                    }
                    "--overwrite" => {
                        overwrite = true;
                        index += 1;
                    }
                    _ => {
                        return Err(EzeeError::InvalidArgument(
                            "unknown render-range option".into(),
                        ));
                    }
                }
            }
            std::fs::create_dir_all(&output_dir)?;
            let control = ezee_core::RenderControl::default();
            let frames = ezee_core::render_range_to_directory(
                &scene,
                &scene.render_settings,
                start,
                end,
                step,
                &output_dir,
                format,
                overwrite,
                &control,
            )?;
            println!("{}", serde_json::to_string_pretty(&frames)?);
        }
        "export-gltf" if args.len() == 3 => {
            let scene = Scene::open(&args[1])?;
            let report = scene.export_gltf(&args[2])?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "import-gltf" if args.len() == 3 => {
            if std::path::Path::new(&args[2]).exists() {
                return Err(EzeeError::InvalidArgument(
                    "project already exists; choose a new path".into(),
                ));
            }
            let (scene, report) = Scene::from_gltf(&args[1])?;
            scene.save_new(&args[2])?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "import-obj" if args.len() >= 3 => {
            let options = parse_obj_options(&args[3..])?;
            if std::path::Path::new(&args[2]).exists() {
                return Err(EzeeError::InvalidArgument(
                    "project already exists; choose a new path".into(),
                ));
            }
            let (scene, report) = Scene::from_obj_with_options(&args[1], &options)?;
            scene.save_new(&args[2])?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "run" if args.len() == 3 || (args.len() == 4 && args[3] == "--dry-run") => {
            let mut scene = Scene::open(&args[1])?;
            let bytes = if args[2] == "-" {
                io::read_to_string(io::stdin())?.into_bytes()
            } else {
                fs::read(&args[2])?
            };
            let commands: Vec<Command> = serde_json::from_slice(&bytes)?;
            let dry_run = args.len() == 4;
            let result = scene.execute_batch_from(
                scene.project_id,
                scene.revision,
                commands,
                dry_run,
                ezee_core::CommandOrigin::new("cli", "run"),
            )?;
            if !dry_run {
                scene.save(&args[1])?;
            }
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        "replay" if args.len() == 3 || (args.len() == 4 && args[3] == "--dry-run") => {
            let bytes = if args[1] == "-" {
                io::read_to_string(io::stdin())?.into_bytes()
            } else {
                fs::read(&args[1])?
            };
            let log: ezee_core::CommandLogFile = serde_json::from_slice(&bytes)?;
            let scene = log.replay()?;
            if args.len() == 3 {
                scene.save_new(&args[2])?;
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "path":args[2],"dry_run":args.len()==4,"project_id":scene.project_id,
                    "revision":scene.revision,"digest":scene.digest()?,"entries":log.entries.len(),
                }))?
            );
        }
        "serve" if args.len() <= 2 => {
            let mut scene = if args.len() == 2 {
                Scene::open(&args[1])?
            } else {
                Scene::default()
            };
            let stdin = io::stdin();
            let render_jobs = ezee_core::RenderJobManager::default();
            let output = Arc::new(Mutex::new(io::BufWriter::new(io::stdout())));
            let events_enabled = Arc::new(AtomicBool::new(false));
            let mut events_stop = Arc::new(AtomicBool::new(false));
            let mut event_thread = None;
            for line in stdin.lock().lines() {
                let line = line?;
                let method = serde_json::from_str::<protocol::Request>(&line)
                    .ok()
                    .map(|request| request.method);
                let response = protocol::handle_line_with_jobs(&mut scene, &line, &render_jobs);
                {
                    let mut output = output.lock().expect("serve output poisoned");
                    serde_json::to_writer(&mut *output, &response)?;
                    writeln!(output)?;
                    output.flush()?;
                }
                if method.as_deref() == Some("render.job.subscribe") && response.error.is_none() {
                    events_enabled.store(true, Ordering::Release);
                    if event_thread.is_none() {
                        events_stop = Arc::new(AtomicBool::new(false));
                        let receiver = render_jobs.subscribe();
                        let output = output.clone();
                        let enabled = events_enabled.clone();
                        let stop = events_stop.clone();
                        event_thread = Some(thread::spawn(move || {
                            while !stop.load(Ordering::Acquire) {
                                let event = match receiver
                                    .recv_timeout(std::time::Duration::from_millis(100))
                                {
                                    Ok(event) => event,
                                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                                };
                                if !enabled.load(Ordering::Acquire) {
                                    continue;
                                }
                                let notification =
                                    protocol::render_job_progress_notification(&event);
                                let Ok(mut output) = output.lock() else {
                                    break;
                                };
                                if serde_json::to_writer(&mut *output, &notification).is_err()
                                    || writeln!(output).is_err()
                                    || output.flush().is_err()
                                {
                                    break;
                                }
                            }
                        }));
                    }
                } else if method.as_deref() == Some("render.job.unsubscribe")
                    && response.error.is_none()
                {
                    events_enabled.store(false, Ordering::Release);
                    events_stop.store(true, Ordering::Release);
                    if let Some(thread) = event_thread.take() {
                        let _ = thread.join();
                    }
                }
            }
            events_enabled.store(false, Ordering::Release);
            events_stop.store(true, Ordering::Release);
            if let Some(thread) = event_thread.take() {
                let _ = thread.join();
            }
        }
        "registry" | "commands" | "actions" => {
            let json_output = args.iter().skip(1).any(|arg| arg == "--json");
            let names: Vec<_> = args
                .iter()
                .skip(1)
                .filter(|arg| arg.as_str() != "--json")
                .collect();
            if names.len() > 1 {
                return Err(EzeeError::InvalidArgument(
                    "use registry/commands/actions [name] [--json]".into(),
                ));
            }
            let name = names.first().map(|name| name.as_str());
            let registry = if args[0] == "actions" {
                ezee_core::discover_actions(name)?
            } else if args[0] == "registry" {
                ezee_core::discover_registry(name, json_output)?
            } else {
                ezee_core::discover_commands(name, json_output)?
            };
            if json_output || name.is_some() {
                println!("{}", serde_json::to_string_pretty(&registry)?);
            } else if args[0] == "actions" {
                for descriptor in ezee_core::action_registry() {
                    println!(
                        "{:26} v{}  {}",
                        descriptor.name, descriptor.version, descriptor.label
                    );
                }
            } else if args[0] == "commands" {
                for descriptor in ezee_core::command_registry() {
                    println!(
                        "{:42} v{}  {}",
                        descriptor.name, descriptor.version, descriptor.summary
                    );
                }
            } else {
                for entry in registry["entries"].as_array().expect("registry entries") {
                    println!(
                        "{:26} {:14} {}",
                        entry["name"].as_str().unwrap_or(""),
                        entry["kind"].as_str().unwrap_or(""),
                        entry["label"].as_str().unwrap_or("")
                    );
                }
            }
        }
        "compatibility" if args.len() == 1 || (args.len() == 2 && args[1] == "--json") => {
            println!(
                "{}",
                serde_json::to_string_pretty(&ezee_core::protocol::compatibility_document())?
            );
        }
        "schema" if args.len() == 1 => {
            let mut scene = Scene::default();
            let response = protocol::handle_line(
                &mut scene,
                r#"{"jsonrpc":"2.0","id":1,"method":"protocol.describe"}"#,
            );
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        _ => {
            return Err(EzeeError::InvalidArgument(
                "unknown command or incorrect arguments; use --help".into(),
            ))
        }
    }
    Ok(())
}

fn parse_obj_options(args: &[String]) -> ezee_core::Result<ezee_core::ObjImportOptions> {
    let mut options = ezee_core::ObjImportOptions::default();
    let mut scale_seen = false;
    let mut axis_seen = false;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let seen = match flag {
            "--meters-per-unit" => &mut scale_seen,
            "--up-axis" => &mut axis_seen,
            _ => {
                return Err(EzeeError::InvalidArgument(format!(
                    "unknown OBJ import option {flag}"
                )))
            }
        };
        if *seen {
            return Err(EzeeError::InvalidArgument(format!(
                "duplicate option {flag}"
            )));
        }
        *seen = true;
        index += 1;
        let value = args
            .get(index)
            .ok_or_else(|| EzeeError::InvalidArgument(format!("{flag} requires a value")))?;
        match flag {
            "--meters-per-unit" => {
                options.meters_per_unit = value.parse().map_err(|_| {
                    EzeeError::InvalidArgument(
                        "--meters-per-unit must be a finite positive number".into(),
                    )
                })?
            }
            "--up-axis" => {
                options.up_axis = match value.as_str() {
                    "x" => ezee_core::ObjUpAxis::X,
                    "y" => ezee_core::ObjUpAxis::Y,
                    "z" => ezee_core::ObjUpAxis::Z,
                    _ => {
                        return Err(EzeeError::InvalidArgument(
                            "--up-axis must be x, y, or z".into(),
                        ))
                    }
                }
            }
            _ => unreachable!(),
        }
        index += 1;
    }
    options.validate()?;
    Ok(options)
}

fn parse_snapshot_params(args: &[String], snapshot: bool) -> ezee_core::Result<serde_json::Value> {
    use serde_json::{json, Map, Value};

    let mut params = Map::new();
    let mut object_ids = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let option = args[index].as_str();
        match option {
            "--json" => {}
            "--selected-only" | "--include-hidden" => {
                let key = option.trim_start_matches("--").replace('-', "_");
                if params.insert(key, Value::Bool(true)).is_some() {
                    return Err(EzeeError::InvalidArgument(format!(
                        "duplicate option {option}"
                    )));
                }
            }
            "--object-id" | "--target" | "--frame" | "--max-objects" | "--max-vertices"
            | "--max-edges" => {
                if !snapshot && matches!(option, "--max-vertices" | "--max-edges") {
                    return Err(EzeeError::InvalidArgument(format!(
                        "{option} requires snapshot"
                    )));
                }
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    EzeeError::InvalidArgument(format!("{option} requires a value"))
                })?;
                let key = option.trim_start_matches("--").replace('-', "_");
                let parsed = match option {
                    "--target" => {
                        if !matches!(value.as_str(), "source" | "viewport" | "render") {
                            return Err(EzeeError::InvalidArgument(
                                "--target must be source, viewport, or render".into(),
                            ));
                        }
                        json!(value)
                    }
                    "--frame" => {
                        let frame = value.parse::<f32>().map_err(|_| {
                            EzeeError::InvalidArgument("--frame must be a finite number".into())
                        })?;
                        if !frame.is_finite() {
                            return Err(EzeeError::InvalidArgument(
                                "--frame must be a finite number".into(),
                            ));
                        }
                        json!(frame)
                    }
                    _ => json!(value.parse::<u64>().map_err(|_| {
                        EzeeError::InvalidArgument(format!("{option} must be an unsigned integer"))
                    })?),
                };
                if option == "--object-id" {
                    if parsed == json!(0) {
                        return Err(EzeeError::InvalidArgument(
                            "--object-id must be a positive integer".into(),
                        ));
                    }
                    object_ids.push(parsed);
                } else if params.insert(key, parsed).is_some() {
                    return Err(EzeeError::InvalidArgument(format!(
                        "duplicate option {option}"
                    )));
                }
            }
            _ => {
                return Err(EzeeError::InvalidArgument(format!(
                    "unknown summary/snapshot option {option}"
                )));
            }
        }
        index += 1;
    }
    if !object_ids.is_empty() {
        params.insert("object_ids".into(), json!(object_ids));
    }
    Ok(Value::Object(params))
}

fn print_diagnostics(report: &ezee_core::MeshDiagnostics) {
    println!(
        "Editable: {} | Renderable: {} | {} errors, {} warnings",
        report.valid_editable,
        report.valid_renderable,
        report.error_count(),
        report.warning_count()
    );
    println!(
        "{} vertices, {} edges, {} faces, {} boundary edges",
        report.stats.vertices, report.stats.edges, report.stats.faces, report.stats.boundary_edges
    );
    for issue in &report.issues {
        println!("{:?} [{}]: {}", issue.severity, issue.code, issue.message);
        println!("  {}", issue.suggestion);
        if !issue.vertex_ids.is_empty() || !issue.edges.is_empty() || !issue.face_ids.is_empty() {
            println!(
                "  vertices={:?} edges={:?} faces={:?}",
                issue.vertex_ids, issue.edges, issue.face_ids
            );
        }
    }
    println!("Global surface intersections: not checked");
}
