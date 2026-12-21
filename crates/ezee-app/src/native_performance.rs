//! Bounded native-app frame measurements, activated only by an explicit opt-in.
//!
//! Each scripted action runs before the ordinary egui update. The matching
//! end hook waits for the production viewport device. This includes native
//! panel/layout work, while excluding egui GPU composition, OS input delivery,
//! compositor/presentation latency, and application FPS claims.

use crate::{interaction::SelectionMode, keymap::Action, EzeeApp};
use eframe::{egui, egui_wgpu};
use ezee_core::{Command, ObjectId, Scene, Transform};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, error::Error, fs, io::Write, path::PathBuf, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
const DEFAULT_REPEATS: usize = 3;
const DEFAULT_SIDE: usize = 320;
const MAX_REPEATS: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartupScene {
    DefaultCube,
    Empty,
}

impl StartupScene {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "default_cube" => Ok(Self::DefaultCube),
            "empty" => Ok(Self::Empty),
            _ => Err(format!(
                "EZEE_NATIVE_BENCH_STARTUP_SCENE must be default_cube or empty, got {value:?}"
            )
            .into()),
        }
    }

    fn from_environment() -> Result<Self> {
        match std::env::var("EZEE_NATIVE_BENCH_STARTUP_SCENE") {
            Ok(value) => Self::parse(&value),
            Err(std::env::VarError::NotPresent) => Ok(Self::DefaultCube),
            Err(error) => Err(error.into()),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::DefaultCube => "default_cube",
            Self::Empty => "empty",
        }
    }

    fn is_empty(self) -> bool {
        matches!(self, Self::Empty)
    }

    fn descriptor(self) -> Value {
        if self.is_empty() {
            json!({"kind":self.label(),"objects":0,"vertices":0,"faces":0,"triangles":0,
                "empty_scene":true,"default_cube_constructed":false})
        } else {
            json!({"kind":self.label(),"objects":1,"vertices":8,"faces":6,"triangles":12,
                "empty_scene":false,"default_cube_constructed":true})
        }
    }
}

fn require_startup_scene(scene: &Scene, expected: StartupScene) -> Result<()> {
    scene.validate()?;
    match expected {
        StartupScene::DefaultCube => {
            let object = scene.object(ObjectId(1))?;
            if scene.objects().len() != 1
                || object.mesh.vertices.len() != 8
                || object.mesh.faces.len() != 6
                || object.transform != Transform::default()
                || !object.modifiers.is_empty()
            {
                return Err("native startup benchmark requires the unmodified default cube".into());
            }
        }
        StartupScene::Empty => {
            if !scene.objects().is_empty()
                || scene.selection() != &ezee_core::Selection::default()
                || scene.revision != 0
            {
                return Err("empty startup probe requires a pristine empty scene".into());
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    output: PathBuf,
    files: PathBuf,
    repeats: usize,
    side: usize,
    startup_scene: StartupScene,
    started: Instant,
}

impl Request {
    /// The app chooses its initial scene before constructing the viewport or
    /// laying out its first frame. Empty probes must never construct a cube.
    pub(crate) fn starts_empty(&self) -> bool {
        self.startup_scene.is_empty()
    }

    /// Parse once at the beginning of main so startup has an honest origin.
    /// Invalid settings fail rather than silently changing the experiment.
    pub(crate) fn from_environment(started: Instant) -> Result<Option<Self>> {
        let Some(output) = std::env::var_os("EZEE_NATIVE_BENCH_OUTPUT") else {
            return Ok(None);
        };
        let output = PathBuf::from(output);
        let output = if output.is_absolute() {
            output
        } else {
            std::env::current_dir()?.join(output)
        };
        let repeats =
            bounded_environment("EZEE_NATIVE_BENCH_REPEATS", DEFAULT_REPEATS, 1, MAX_REPEATS)?;
        let side = bounded_environment("EZEE_NATIVE_BENCH_SIDE", DEFAULT_SIDE, 2, DEFAULT_SIDE)?;
        let startup_scene = StartupScene::from_environment()?;
        let stem = output
            .file_stem()
            .ok_or("native benchmark output requires a file name")?;
        let mut files_name = stem.to_os_string();
        files_name.push("-files");
        let files = output.with_file_name(files_name);
        if output.exists() || files.exists() {
            return Err("native benchmark output or its artifact directory already exists".into());
        }
        Ok(Some(Self {
            output,
            files,
            repeats,
            side,
            startup_scene,
            started,
        }))
    }
}

fn bounded_environment(name: &str, default: usize, min: usize, max: usize) -> Result<usize> {
    let value = match std::env::var(name) {
        Ok(value) => value
            .parse::<usize>()
            .map_err(|_| format!("{name} must be an integer"))?,
        Err(std::env::VarError::NotPresent) => default,
        Err(error) => return Err(error.into()),
    };
    if !(min..=max).contains(&value) {
        return Err(format!("{name} must be in {min}..={max}").into());
    }
    Ok(value)
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Startup,
    DenseCold,
    DenseWarm(usize),
    Orbit(usize),
    Preview(usize),
    Apply(usize),
    Save(usize),
    Render(usize),
}

impl Phase {
    fn label(self) -> &'static str {
        match self {
            Self::Startup => "startup_first_update",
            Self::DenseCold => "dense_cold_update",
            Self::DenseWarm(_) => "dense_warm_update",
            Self::Orbit(_) => "dense_scripted_orbit",
            Self::Preview(_) => "dense_numeric_object_preview",
            Self::Apply(_) => "dense_object_apply",
            Self::Save(_) => "dense_native_save",
            Self::Render(_) => "small_native_render",
        }
    }

    fn sample(self) -> usize {
        match self {
            Self::Startup | Self::DenseCold => 0,
            Self::DenseWarm(i)
            | Self::Orbit(i)
            | Self::Preview(i)
            | Self::Apply(i)
            | Self::Save(i)
            | Self::Render(i) => i,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct FrameSample {
    stage: &'static str,
    sample: usize,
    action_cpu_ms: f64,
    ui_update_cpu_ms: f64,
    ui_update_viewport_complete_ms: f64,
    viewport_resolution: [u32; 2],
}

pub(crate) struct Probe {
    request: Request,
    state: egui_wgpu::RenderState,
    phase: Phase,
    frame_started: Option<Instant>,
    action_ms: f64,
    viewport_result: Option<std::result::Result<(), String>>,
    viewport_resolution: [u32; 2],
    frames: Vec<FrameSample>,
    startup_main_ms: Option<f64>,
    dense_setup_ms: f64,
    dense_digest: String,
    render_digest: Option<String>,
    saved: Vec<PathBuf>,
    renders: Vec<PathBuf>,
    render_started: bool,
}

impl Probe {
    pub(crate) fn new(request: Request, state: egui_wgpu::RenderState) -> Result<Self> {
        if let Some(parent) = request.output.parent() {
            fs::create_dir_all(parent)?;
        }
        // create_dir is intentionally exclusive: concurrent/stale runs cannot
        // reuse artifacts and be mistaken for fresh native evidence.
        fs::create_dir(&request.files)?;
        Ok(Self {
            request,
            state,
            phase: Phase::Startup,
            frame_started: None,
            action_ms: 0.0,
            viewport_result: None,
            viewport_resolution: [0, 0],
            frames: Vec::new(),
            startup_main_ms: None,
            dense_setup_ms: 0.0,
            dense_digest: String::new(),
            render_digest: None,
            saved: Vec::new(),
            renders: Vec::new(),
            render_started: false,
        })
    }

    /// Called before the ordinary UI update; the caller temporarily takes the
    /// probe out of EzeeApp so the action uses normal app methods safely.
    pub(crate) fn begin_frame(&mut self, app: &mut EzeeApp, ctx: &egui::Context) -> Result<()> {
        self.frame_started = Some(Instant::now());
        self.viewport_result = None;
        let action_started = Instant::now();
        match self.phase {
            Phase::Startup => {
                if app.first_launch || app.help_open || app.recovery_dialog {
                    return Err("native benchmark requires isolated settings with onboarding/recovery dismissed".into());
                }
                let settings = app
                    .options
                    .settings
                    .as_ref()
                    .ok_or("native benchmark needs explicit isolated settings")?;
                let mut settings_name = self
                    .request
                    .output
                    .file_stem()
                    .ok_or("native benchmark output requires a stem")?
                    .to_os_string();
                settings_name.push("-settings");
                let expected_settings = self
                    .request
                    .output
                    .with_file_name(settings_name)
                    .join("settings.json");
                if settings.canonicalize()? != expected_settings.canonicalize()? {
                    return Err(
                        "native benchmark settings must use its dedicated output-stem directory"
                            .into(),
                    );
                }
                let directory = settings
                    .parent()
                    .ok_or("native benchmark settings need an isolated directory")?;
                if app.autosave.settings().0
                    || !app.recovery_candidates.is_empty()
                    || directory.join("recovery").exists()
                    || directory.join("keymap-overrides.json").exists()
                {
                    return Err("native benchmark settings must disable autosave and contain no recovery or keymap overrides".into());
                }
                require_startup_scene(&app.scene, self.request.startup_scene)?;
            }
            Phase::DenseCold | Phase::DenseWarm(_) => {}
            Phase::Orbit(_) => app.camera.yaw += 0.02,
            Phase::Preview(i) => {
                app.draft.translation = [0.0, 0.0, (i + 1) as f32 * 0.02];
                app.draft_dirty = true;
            }
            Phase::Apply(i) => {
                let revision = app.scene.revision;
                app.commit_transform(
                    ObjectId(1),
                    Transform {
                        translation: [0.0, 0.0, (i + 1) as f32 * 0.02],
                        ..Default::default()
                    },
                );
                if app.scene.revision != revision + 1 || app.status != "scene.transform" {
                    return Err(format!("native benchmark Apply failed: {}", app.status).into());
                }
            }
            Phase::Save(i) => {
                let path = self.request.files.join(format!("dense-{i}.ezee"));
                if !app.save_to(path.clone()) {
                    return Err(format!("native benchmark Save failed: {}", app.status).into());
                }
                self.saved.push(path);
            }
            Phase::Render(i) => {
                if !self.render_started {
                    app.path = self
                        .request
                        .files
                        .join(format!("render-{i}.ezee"))
                        .to_string_lossy()
                        .into_owned();
                    app.render_png(ctx);
                    self.render_started = true;
                    if !app.native_render.is_active() {
                        return Err(format!(
                            "native benchmark Render failed to start: {}",
                            app.status
                        )
                        .into());
                    }
                }
            }
        }
        self.action_ms = elapsed_ms(action_started);
        Ok(())
    }

    /// Feed the result of the ordinary viewport render, not a substitute
    /// offscreen render. A failed viewport never produces a successful report.
    pub(crate) fn viewport_rendered(
        &mut self,
        result: &ezee_core::Result<()>,
        resolution: [u32; 2],
    ) {
        self.viewport_result = Some(
            result
                .as_ref()
                .map(|_| ())
                .map_err(|error| error.to_string()),
        );
        self.viewport_resolution = resolution;
    }

    /// Called after the ordinary UI update. true means report publication
    /// succeeded and the dedicated benchmark window can close.
    pub(crate) fn end_frame(&mut self, app: &mut EzeeApp, ctx: &egui::Context) -> Result<bool> {
        let started = self
            .frame_started
            .take()
            .ok_or("native benchmark frame was not started")?;
        let ui_update_cpu_ms = elapsed_ms(started);
        match self.viewport_result.take() {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                return Err(format!("native benchmark viewport failed: {error}").into())
            }
            None => return Err("native benchmark frame did not render a viewport".into()),
        }
        if matches!(self.phase, Phase::Render(_))
            && self.render_started
            && app.native_render.is_active()
        {
            // Native PNG/EXR output is produced by an asynchronous worker. Keep
            // the benchmark window alive until poll_native_render has published
            // the completed preview and status on a later UI frame.
            self.action_ms = 0.0;
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            return Ok(false);
        }
        self.state.device.poll(egui_wgpu::wgpu::Maintain::Wait);
        let complete_ms = elapsed_ms(started);
        self.frames.push(FrameSample {
            stage: self.phase.label(),
            sample: self.phase.sample(),
            action_cpu_ms: self.action_ms,
            ui_update_cpu_ms,
            ui_update_viewport_complete_ms: complete_ms,
            viewport_resolution: self.viewport_resolution,
        });
        match self.phase {
            Phase::Startup => {
                self.startup_main_ms = Some(elapsed_ms(self.request.started));
                eprintln!("EZEE_NATIVE_PERF_READY");
                let setup = Instant::now();
                let scene = dense_fixture(self.request.side)?;
                self.dense_digest = scene.digest()?;
                install_scene(app, scene)?;
                self.dense_setup_ms = elapsed_ms(setup);
                self.phase = Phase::DenseCold;
            }
            Phase::DenseCold => self.phase = Phase::DenseWarm(0),
            Phase::DenseWarm(i) => {
                self.phase = next(i, self.request.repeats, Phase::DenseWarm, Phase::Orbit(0))
            }
            Phase::Orbit(i) => {
                self.require_dense_unchanged(app)?;
                self.phase = next(i, self.request.repeats, Phase::Orbit, Phase::Preview(0));
            }
            Phase::Preview(i) => {
                self.require_dense_unchanged(app)?;
                if !app.draft_dirty
                    || app.draft.translation != [0.0, 0.0, (i + 1) as f32 * 0.02]
                    || app.transform_preview().as_ref() != Some(&app.draft)
                {
                    return Err(
                        "native numeric preview draft was not retained through the UI update"
                            .into(),
                    );
                }
                self.phase = next(i, self.request.repeats, Phase::Preview, Phase::Apply(0));
                if matches!(self.phase, Phase::Apply(_)) {
                    app.sync_draft();
                }
            }
            Phase::Apply(i) => {
                if app.scene.digest()? == self.dense_digest
                    || app.scene.object(ObjectId(1))?.transform
                        != (Transform {
                            translation: [0.0, 0.0, (i + 1) as f32 * 0.02],
                            ..Default::default()
                        })
                    || app.has_pending_drafts()
                {
                    return Err("native benchmark Apply did not change the fixture".into());
                }
                app.action(Action::Undo);
                self.require_dense_unchanged(app)?;
                self.phase = next(i, self.request.repeats, Phase::Apply, Phase::Save(0));
            }
            Phase::Save(i) => {
                self.require_dense_unchanged(app)?;
                let saved = self
                    .saved
                    .last()
                    .ok_or("native benchmark Save has no artifact")?;
                if Scene::open(saved)?.digest()? != self.dense_digest || app.is_dirty() {
                    return Err("native benchmark Save/reopen did not preserve the fixture".into());
                }
                self.phase = next(i, self.request.repeats, Phase::Save, Phase::Render(0));
                if matches!(self.phase, Phase::Render(_)) {
                    install_scene(app, render_fixture()?)?;
                }
            }
            Phase::Render(i) => {
                let path = PathBuf::from(&app.path).with_extension("png");
                if app.native_render.is_active() {
                    // The completion frame can race the UI poll; leave the
                    // probe in Render and let the next frame observe the
                    // published outcome.
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                    return Ok(false);
                }
                if !path.is_file() || !app.status.starts_with("Render ready:") {
                    return Err(format!("native benchmark Render failed: {}", app.status).into());
                }
                let digest = app
                    .render_preview
                    .as_ref()
                    .ok_or("native render did not create a preview")?
                    .digest
                    .clone();
                if self
                    .render_digest
                    .as_ref()
                    .is_some_and(|previous| previous != &digest)
                {
                    return Err("native benchmark render digest changed between repetitions".into());
                }
                self.render_digest = Some(digest);
                self.renders.push(path);
                self.render_started = false;
                if i + 1 == self.request.repeats {
                    self.write_report()?;
                    app.document_guard.close_allowed = true;
                    eprintln!("EZEE_NATIVE_PERF_DONE");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return Ok(true);
                }
                self.phase = Phase::Render(i + 1);
            }
        }
        ctx.request_repaint();
        Ok(false)
    }

    fn require_dense_unchanged(&self, app: &EzeeApp) -> Result<()> {
        if app.scene.digest()? != self.dense_digest {
            return Err("native benchmark changed the committed fixture unexpectedly".into());
        }
        Ok(())
    }

    fn write_report(&self) -> Result<()> {
        let gpu = self.state.adapter.get_info();
        let mut grouped = BTreeMap::<&str, Vec<&FrameSample>>::new();
        for frame in &self.frames {
            grouped.entry(frame.stage).or_default().push(frame);
        }
        let stages: BTreeMap<_, _> = grouped.into_iter().map(|(stage, frames)| (stage, json!({
            "action_cpu": stats(frames.iter().map(|f| f.action_cpu_ms).collect()),
            "ui_update_cpu": stats(frames.iter().map(|f| f.ui_update_cpu_ms).collect()),
            "ui_update_viewport_complete": stats(frames.iter().map(|f| f.ui_update_viewport_complete_ms).collect()),
        }))).collect();
        let report = json!({
            "benchmark": "ezee_native_performance", "benchmark_version": 2,
            "configuration": if cfg!(debug_assertions) { "debug" } else { "release" },
            "platform": std::env::consts::OS, "architecture": std::env::consts::ARCH,
            "gpu": gpu.name, "backend": format!("{:?}", gpu.backend),
            "vendor": gpu.vendor, "device": gpu.device,
            "main_to_first_ui_update_viewport_complete_ms": self.startup_main_ms,
            "startup_scene": self.request.startup_scene.descriptor(),
            "empty_scene_startup_budget_verified":false,
            "dense_fixture_setup_ms": self.dense_setup_ms,
            "fixture": {"kind":"deformed_quad_terrain", "side":self.request.side,
                "objects":1, "vertices":(self.request.side+1).pow(2),
                "faces":self.request.side.pow(2)*2, "triangles":self.request.side.pow(2)*2,
                "source_digest":self.dense_digest, "edit_kind":"object_transform",
                "surface":"quad_grid", "triangulated":true, "face_arity":3},
            "render_fixture": {"kind":"cube", "vertices":8,"triangles":12,
                "resolution":[64,48], "samples":1,"max_bounces":1,"pixel_digest":self.render_digest},
            "repeats":self.request.repeats, "frames":self.frames, "stages":stages,
            "artifacts":{"projects":self.saved,"renders":self.renders},
            "checks":{"isolated_settings_no_recovery":true,
                "preview_preserves_committed_content":true,"apply_undo_preserves_content":true,
                "save_reopen_digest_equal":true,"render_digest_equal":true},
            "measurement_boundary": {
                "startup":"main entry through the selected initial scene's first ordinary egui UI update and viewport-device completion; excludes loader time before main, input delivery, presentation, and cache qualification; not interactive startup acceptance",
                "action_cpu":"scripted native method or camera/draft change before ordinary UI layout",
                "ui_update_cpu":"scripted action + ordinary native UI update + viewport submission; excludes egui GPU composition",
                "ui_update_viewport_complete":"same update through a synchronous production-device wait; includes prior queued work",
                "preview":"numeric object transform draft in the production viewport; no mesh component edit",
                "render":"native Render PNG action including synchronous ray tracing, PNG write and preview texture registration; no first-pixel timing",
                "excluded":["OS pointer/keyboard delivery","compositor/presentation latency","application FPS/frame pacing","GPU timestamps","screen-reader acceptance"],
                "public_alpha_gates_complete":false,"native_os_input_verified":false,"presentation_fps_verified":false,
                "interactive_startup_verified":false,"startup_cache_state_verified":false,
            },
            "limitations":["Startup and dense cold frame have one sample per process.",
                "Three repetitions have nearest-rank p95 equal to the maximum; timings are descriptive.",
                "This instrumented dedicated process does not prove human input latency or supported hardware performance."]
        });
        let parent = self
            .request
            .output
            .parent()
            .ok_or("native report has no parent")?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(&serde_json::to_vec_pretty(&report)?)?;
        temporary.write_all(b"\n")?;
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(&self.request.output)
            .map_err(|error| error.error)?;
        Ok(())
    }
}

fn next(i: usize, repeats: usize, current: fn(usize) -> Phase, following: Phase) -> Phase {
    if i + 1 < repeats {
        current(i + 1)
    } else {
        following
    }
}

fn install_scene(app: &mut EzeeApp, scene: Scene) -> Result<()> {
    app.cancel_operation();
    app.scene = scene;
    app.mode = SelectionMode::Object;
    app.tool = Action::Select;
    app.auto_key = false;
    app.render_preview = None;
    app.render_preview_open = false;
    app.document_path = None;
    app.sync_draft();
    app.camera.frame_all(&app.scene, false, None)?;
    Ok(())
}

fn dense_fixture(side: usize) -> Result<Scene> {
    let width = side + 1;
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Native performance terrain".into(),
        size: 2.0,
    })?;
    let vertices: Vec<_> = (0..width * width)
        .map(|i| {
            let x = (i % width) as f32 / side as f32 * 20.0 - 10.0;
            let y = (i / width) as f32 / side as f32 * 20.0 - 10.0;
            json!({"id":i+1,"position":[x,y,0.3*(x*0.7).sin()*(y*0.6).cos()]})
        })
        .collect();
    // Four-vertex faces must be planar. Unlike the sinusoidal viewport-only
    // fixture, each cell is explicitly triangulated before native transactions.
    let faces: Vec<_> = (0..side * side)
        .flat_map(|i| {
            let a = (i / side) * width + i % side + 1;
            [
                json!({"id":vertices.len()+i*2+1,"vertices":[a,a+1,a+width+1]}),
                json!({"id":vertices.len()+i*2+2,"vertices":[a,a+width+1,a+width]}),
            ]
        })
        .collect();
    let next_component = vertices.len() + faces.len() + 1;
    let mut document = serde_json::to_value(&scene)?;
    document["contents"]["objects"]["1"]["mesh"] = json!({"name":"Native performance terrain",
        "next_component_id":next_component,"vertices":vertices,"faces":faces});
    document["contents"]["selection"] =
        json!({"active_object":1,"vertices":[],"edges":[],"faces":[]});
    document["component_watermarks"]["1"] = json!(next_component);
    let scene: Scene = serde_json::from_value(document)?;
    scene.validate()?;
    Ok(scene)
}

fn render_fixture() -> Result<Scene> {
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Native render benchmark".into(),
        size: 2.0,
    })?;
    scene.render_settings.width = 64;
    scene.render_settings.height = 48;
    scene.render_settings.samples = 1;
    scene.render_settings.max_bounces = 1;
    Ok(scene)
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn stats(values: Vec<f64>) -> Value {
    let mut sorted = values.clone();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    let median = if sorted.len() % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) * 0.5
    } else {
        sorted[middle]
    };
    let p95_index = (sorted.len() * 95).div_ceil(100) - 1;
    json!({"samples_ms":values,"median_ms":median,"p95_ms":sorted[p95_index],
        "min_ms":sorted[0],"max_ms":sorted[sorted.len()-1]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_scene_selection_requires_the_matching_pristine_scene() {
        let mut scene = Scene::default();
        require_startup_scene(&scene, StartupScene::Empty).unwrap();
        assert!(require_startup_scene(&scene, StartupScene::DefaultCube).is_err());
        scene
            .execute(Command::CreateCube {
                name: "Cube".into(),
                size: 2.0,
            })
            .unwrap();
        require_startup_scene(&scene, StartupScene::DefaultCube).unwrap();
        assert!(require_startup_scene(&scene, StartupScene::Empty).is_err());
        scene.undo().unwrap();
        assert!(scene.objects().is_empty());
        assert!(require_startup_scene(&scene, StartupScene::Empty).is_err());
    }

    #[test]
    fn startup_scene_settings_reject_unknown_values_and_describe_actual_geometry() {
        let empty = StartupScene::parse("empty").unwrap();
        let cube = StartupScene::parse("default_cube").unwrap();
        assert!(StartupScene::parse("").is_err());
        assert!(StartupScene::parse("EMPTY").is_err());
        assert!(empty.is_empty());
        assert!(!cube.is_empty());
        assert_eq!(empty.descriptor()["objects"], 0);
        assert_eq!(empty.descriptor()["default_cube_constructed"], false);
        assert_eq!(cube.descriptor()["vertices"], 8);
        assert_eq!(cube.descriptor()["default_cube_constructed"], true);
    }

    #[test]
    fn terrain_fixture_is_transaction_valid_with_exact_counts() {
        let mut scene = dense_fixture(4).unwrap();
        let mesh = &scene.object(ObjectId(1)).unwrap().mesh;
        assert_eq!(mesh.vertices.len(), 25);
        assert_eq!(mesh.faces.len(), 32);
        let before = scene.digest().unwrap();
        scene
            .execute(Command::Transform {
                object_id: ObjectId(1),
                transform: Transform {
                    translation: [0.0, 0.0, 0.1],
                    ..Default::default()
                },
            })
            .unwrap();
        assert_ne!(scene.digest().unwrap(), before);
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before);
    }

    #[test]
    fn native_stats_keep_samples_and_use_even_median_and_nearest_rank_p95() {
        let result = stats(vec![4.0, 1.0, 3.0, 2.0]);
        assert_eq!(result["samples_ms"], json!([4.0, 1.0, 3.0, 2.0]));
        assert_eq!(result["median_ms"], 2.5);
        assert_eq!(result["p95_ms"], 4.0);
    }
}
