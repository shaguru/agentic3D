use ezee_core::{Command, Material, Scene, TextureColorSpace, TextureRef};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command as Process, process::Output};

fn run(verb: &str, project: &Path, output: Option<&Path>) -> Output {
    let mut command = Process::new(env!("CARGO_BIN_EXE_ezee"));
    command.arg(verb).arg(project);
    if let Some(output) = output {
        command.arg(output);
    }
    command.output().unwrap()
}

fn assert_error(result: Output, code: &str, detail: &str) {
    assert_eq!(result.status.code(), Some(1));
    assert!(
        result.stdout.is_empty(),
        "failure must not print a success report"
    );
    let info: Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(info["code"], code);
    assert!(info["message"].as_str().unwrap().contains(detail), "{info}");
}

#[test]
fn validate_requires_resolvable_images_but_inspection_still_reports_missing_assets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.ezee");
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Paint".into(),
                base_color_texture: Some(TextureRef {
                    path: "checker.png".into(),
                    color_space: TextureColorSpace::Srgb,
                }),
                ..Material::default()
            },
        })
        .unwrap();
    scene.save(&path).unwrap();
    let original = fs::read(&path).unwrap();
    assert!(run("inspect", &path, None).status.success());
    let assets = run("assets", &path, None);
    assert!(assets.status.success());
    let diagnostics: Value = serde_json::from_slice(&assets.stdout).unwrap();
    assert_eq!(diagnostics[0]["status"], "missing");
    assert_eq!(diagnostics[0]["path"], "checker.png");
    assert_error(
        run("validate", &path, None),
        "invalid_argument",
        "checker.png for material \"Paint\" is missing",
    );
    fs::write(
        dir.path().join("checker.png"),
        include_bytes!("../../../assets/textures/checker.png"),
    )
    .unwrap();
    let repaired = run("validate", &path, None);
    assert!(
        repaired.status.success(),
        "{}",
        String::from_utf8_lossy(&repaired.stderr)
    );
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn invalid_documents_future_schemas_and_failed_render_writes_exit_nonzero() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.ezee");
    let mut scene = Scene::default();
    scene.render_settings.width = 8;
    scene.render_settings.height = 8;
    scene.render_settings.samples = 1;
    scene.save(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    let occupied = dir.path().join("occupied.png");
    fs::write(&occupied, b"untouched").unwrap();
    assert_error(run("render", &path, Some(&occupied)), "io_error", "I/O:");
    assert_eq!(fs::read(&occupied).unwrap(), b"untouched");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let mut broken: Value = serde_json::from_slice(&bytes).unwrap();
    broken["render_settings"]["width"] = json!(0);
    fs::write(&path, serde_json::to_vec(&broken).unwrap()).unwrap();
    assert_error(
        run("validate", &path, None),
        "invalid_argument",
        "render dimensions",
    );
    broken["schema_version"] = json!(9999);
    fs::write(&path, serde_json::to_vec(&broken).unwrap()).unwrap();
    assert_error(run("validate", &path, None), "unsupported_schema", "9999");
}
