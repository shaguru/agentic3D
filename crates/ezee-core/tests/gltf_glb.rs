//! Independent GLB fixtures: no EZEE exporter is used to construct these files.
use ezee_core::{Command, Interpolation, ObjectId, Scene};
use glam::Vec3;
use image::{codecs::png::PngEncoder, ImageEncoder};
use serde_json::{json, Value};
use std::{fs, path::Path};

const JSON: u32 = 0x4e4f_534a;
const BIN: u32 = 0x004e_4942;
const UNKNOWN: u32 = 0x1234_5678;

struct Fixture {
    root: Value,
    bin: Vec<u8>,
}

fn append(bin: &mut Vec<u8>, views: &mut Vec<Value>, bytes: &[u8]) -> usize {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let index = views.len();
    views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":bytes.len()}));
    bin.extend_from_slice(bytes);
    index
}

fn floats(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn make_fixture() -> Fixture {
    let mut bin = Vec::new();
    let mut views = Vec::new();
    append(
        &mut bin,
        &mut views,
        &floats(&[0., 0., 0., 2., 0., 0., 0., 2., 0.]),
    );
    append(
        &mut bin,
        &mut views,
        &floats(&[0., 0., 1., 0., 0., 1., 0., 0., 1.]),
    );
    append(
        &mut bin,
        &mut views,
        &floats(&[0.125, 0.25, 0.875, 0.25, 0.125, 0.75]),
    );
    append(&mut bin, &mut views, &[0, 0, 1, 0, 2, 0]);
    append(&mut bin, &mut views, &floats(&[0., 1.]));
    append(&mut bin, &mut views, &floats(&[0., 0., 0., 1., 2., 3.]));
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
            2,
            2,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    append(&mut bin, &mut views, &png);
    let root = json!({
        "asset":{"version":"2.0","generator":"Independent GLB fixture"},
        "scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[
            {"translation":[4,0,0],"children":[1,2,3]},
            {"name":"GLB triangle","mesh":0},
            {"camera":0,"translation":[0,0,5]},
            {"translation":[2,3,4],"extensions":{"KHR_lights_punctual":{"light":0}}}
        ],
        "meshes":[{"name":"Independent mesh","primitives":[{
            "attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},
            "indices":3,"material":0,"mode":4
        }]}],
        "buffers":[{"byteLength":bin.len()}],"bufferViews":views,
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},
            {"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"},
            {"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"},
            {"bufferView":3,"componentType":5123,"count":3,"type":"SCALAR"},
            {"bufferView":4,"componentType":5126,"count":2,"type":"SCALAR"},
            {"bufferView":5,"componentType":5126,"count":2,"type":"VEC3"}
        ],
        "materials":[{"name":"GLB paint","pbrMetallicRoughness":{
            "baseColorFactor":[0.2,0.4,0.8,1],"metallicFactor":0.3,"roughnessFactor":0.6,
            "baseColorTexture":{"index":0}
        }}],
        "textures":[{"source":0}],"images":[{"bufferView":6,"mimeType":"image/png"}],
        "cameras":[{"type":"perspective","perspective":{"yfov":0.7,"znear":0.1}}],
        "extensionsUsed":["KHR_lights_punctual"],
        "extensions":{"KHR_lights_punctual":{"lights":[{"type":"point","color":[0.5,0.75,1],"intensity":12}]}},
        "animations":[{"samplers":[{"input":4,"output":5,"interpolation":"STEP"}],
            "channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}]}],
        "extras":{"ezee_frame_rate":30,"ezee_current_frame":15}
    });
    Fixture { root, bin }
}

fn padded_json(root: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(root).unwrap();
    while bytes.len() % 4 != 0 {
        bytes.push(b' ');
    }
    bytes
}

fn padded_bin(bin: &[u8]) -> Vec<u8> {
    let mut bytes = bin.to_vec();
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    bytes
}

fn chunks(chunks: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = Vec::from(*b"glTF");
    bytes.extend_from_slice(&2_u32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    for (kind, payload) in chunks {
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&kind.to_le_bytes());
        bytes.extend_from_slice(payload);
    }
    let length = bytes.len() as u32;
    bytes[8..12].copy_from_slice(&length.to_le_bytes());
    bytes
}

fn glb(root: &Value, bin: &[u8]) -> Vec<u8> {
    chunks(&[(JSON, padded_json(root)), (BIN, padded_bin(bin))])
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn near(actual: [f32; 3], expected: [f32; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-5, "{actual:?} != {expected:?}");
    }
}

#[test]
fn independent_glb_imports_geometry_channels_images_hierarchy_camera_light_and_animation() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = make_fixture();
    let path = write(
        dir.path(),
        "independent.glb",
        &glb(&fixture.root, &fixture.bin),
    );
    let (scene, report) = Scene::from_gltf(path).unwrap();
    assert_eq!(
        (
            report.object_count,
            report.mesh_count,
            report.material_count
        ),
        (1, 1, 1)
    );
    assert_eq!(
        (
            report.camera_count,
            report.light_count,
            report.animation_count
        ),
        (1, 1, 1)
    );
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let object = scene.object(report.object_ids[0]).unwrap();
    assert_eq!(object.name, "GLB triangle");
    assert_eq!(object.mesh.vertices.len(), 3);
    assert_eq!(object.mesh.faces.len(), 1);
    assert_eq!(object.mesh.vertices[1].position, [2., 0., 0.]);
    assert_eq!(
        object.mesh.uv0.values().next().unwrap(),
        &vec![[0.125, 0.25], [0.875, 0.25], [0.125, 0.75]]
    );
    for normal in object.mesh.corner_normals.values().flatten() {
        assert_eq!(*normal, [0., 0., 1.]);
    }
    near(
        object
            .transform
            .matrix()
            .transform_point3(Vec3::new(0., 2., 0.))
            .to_array(),
        [4., 0., 2.],
    );
    assert_eq!(object.material.as_deref(), Some("GLB paint"));
    let material = &scene.materials()["GLB paint"];
    assert_eq!(material.base_color, [0.2, 0.4, 0.8, 1.]);
    assert_eq!(material.metallic, 0.3);
    assert_eq!(material.roughness, 0.6);
    assert!(material
        .base_color_texture
        .as_ref()
        .unwrap()
        .path
        .starts_with("ezee-managed://"));
    assert_eq!(scene.managed_images().len(), 1);
    let assets = scene.load_assets();
    assert!(assets
        .diagnostics
        .iter()
        .all(|entry| entry.status == "ready"));
    assert_eq!(
        assets.images.values().next().unwrap().rgba,
        vec![0, 0, 255, 255, 255, 255, 255, 255, 255, 0, 0, 255, 0, 255, 0, 255]
    );
    near(scene.render_settings.camera.position, [4., -5., 0.]);
    near(scene.render_settings.camera.target, [4., 5., 0.]);
    near(scene.render_settings.camera.up, [0., 0., 1.]);
    assert!((scene.render_settings.camera.fov_degrees - 0.7_f32.to_degrees()).abs() < 1e-5);
    assert_eq!(scene.render_settings.lights.len(), 1);
    near(scene.render_settings.lights[0].position, [6., -4., 3.]);
    assert_eq!(scene.render_settings.lights[0].color, [0.5, 0.75, 1.]);
    assert_eq!(scene.render_settings.lights[0].intensity, 12.);
    assert_eq!(scene.animation_settings.frame_rate, 30.);
    assert_eq!(scene.current_frame, 15.);
    let keys = &object.transform_keyframes;
    assert_eq!(keys.len(), 2);
    assert_eq!([keys[0].frame, keys[1].frame], [0., 30.]);
    assert!(keys
        .iter()
        .all(|key| key.interpolation == Interpolation::Step));
    near(keys[0].transform.translation, [4., 0., 0.]);
    near(keys[1].transform.translation, [5., -3., 2.]);
    near(object.transform_at(15.).unwrap().translation, [4., 0., 0.]);
    scene.validate().unwrap();
}

#[test]
fn same_json_and_binary_have_exact_gltf_glb_scene_and_resolved_journal_parity() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = make_fixture();
    let glb_path = write(dir.path(), "same.glb", &glb(&fixture.root, &fixture.bin));
    let mut root = fixture.root;
    root["buffers"][0]["uri"] = json!("same.bin");
    write(dir.path(), "same.bin", &fixture.bin);
    let gltf_path = write(
        dir.path(),
        "same.gltf",
        &serde_json::to_vec_pretty(&root).unwrap(),
    );
    let mut json_scene = Scene::default();
    let mut binary_scene = json_scene.clone();
    let mut json_report =
        serde_json::to_value(json_scene.import_gltf(&gltf_path).unwrap()).unwrap();
    let mut binary_report =
        serde_json::to_value(binary_scene.import_gltf(&glb_path).unwrap()).unwrap();
    json_report["path"] = Value::Null;
    binary_report["path"] = Value::Null;
    assert_eq!(json_report, binary_report);
    assert_eq!(json_scene.objects(), binary_scene.objects());
    assert_eq!(json_scene.materials(), binary_scene.materials());
    assert_eq!(json_scene.managed_images(), binary_scene.managed_images());
    assert_eq!(json_scene.render_settings, binary_scene.render_settings);
    assert_eq!(json_scene.digest().unwrap(), binary_scene.digest().unwrap());
    assert_eq!(
        serde_json::to_value(json_scene.command_log_file().unwrap()).unwrap(),
        serde_json::to_value(binary_scene.command_log_file().unwrap()).unwrap()
    );
}

#[test]
fn glb_history_save_reopen_and_journal_replay_do_not_need_source_files() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = make_fixture();
    let path = write(dir.path(), "source.glb", &glb(&fixture.root, &fixture.bin));
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Keep".into(),
            size: 2.,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: ezee_core::Material {
                name: "GLB paint".into(),
                ..Default::default()
            },
        })
        .unwrap();
    let before = scene.digest().unwrap();
    let report = scene.import_gltf(&path).unwrap();
    assert_eq!(
        scene
            .object(report.object_ids[0])
            .unwrap()
            .material
            .as_deref(),
        Some("GLB paint (2)")
    );
    let after = scene.digest().unwrap();
    scene.undo().unwrap();
    assert_eq!(scene.digest().unwrap(), before);
    assert!(scene.managed_images().is_empty());
    scene.redo().unwrap();
    assert_eq!(scene.digest().unwrap(), after);
    let log = scene.command_log_file().unwrap();
    fs::remove_file(path).unwrap();
    let saved = dir.path().join("saved.ezee");
    scene.save(&saved).unwrap();
    let reopened = Scene::open(saved).unwrap();
    let replay = log.replay().unwrap();
    for restored in [&reopened, &replay] {
        assert_eq!(restored.digest().unwrap(), after);
        assert_eq!(restored.objects(), scene.objects());
        assert_eq!(restored.managed_images(), scene.managed_images());
        assert!(restored
            .load_assets()
            .diagnostics
            .iter()
            .all(|entry| entry.status == "ready"));
    }
}

#[test]
fn legal_json_spaces_and_zero_to_three_bin_padding_bytes_are_supported() {
    let dir = tempfile::tempdir().unwrap();
    for padding in 0..4 {
        let mut fixture = make_fixture();
        // Unreferenced authored bytes may be nonzero; only framing padding is zero.
        while (4 - fixture.bin.len() % 4) % 4 != padding {
            fixture.bin.push(0x7b);
        }
        fixture.root["buffers"][0]["byteLength"] = json!(fixture.bin.len());
        fixture.root["extras"]["ignored"] = json!("");
        let mut suffix = String::new();
        while (4 - serde_json::to_vec(&fixture.root).unwrap().len() % 4) % 4 != padding {
            suffix.push('x');
            fixture.root["extras"]["ignored"] = json!(suffix);
        }
        let path = write(
            dir.path(),
            &format!("padding-{padding}.glb"),
            &glb(&fixture.root, &fixture.bin),
        );
        let (scene, report) = Scene::from_gltf(path).unwrap();
        assert_eq!(report.object_count, 1);
        assert_eq!(scene.managed_images().len(), 1);
    }
}

fn assert_atomic_failures(dir: &Path, cases: Vec<(&str, Vec<u8>)>) {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Protected".into(),
            size: 2.,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "Redo".into(),
            size: 3.,
        })
        .unwrap();
    scene.undo().unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let history = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let digest = scene.digest().unwrap();
    for (name, bytes) in cases {
        let path = write(dir, &format!("{name}.glb"), &bytes);
        assert!(
            scene.import_gltf(path).is_err(),
            "accepted malformed GLB {name}"
        );
        assert_eq!(
            serde_json::to_value(&scene).unwrap(),
            before,
            "mutated scene for {name}"
        );
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            history,
            "mutated journal for {name}"
        );
        assert_eq!(scene.digest().unwrap(), digest);
        assert!(scene.can_redo(), "destroyed redo for {name}");
    }
    scene.redo().unwrap();
    assert_eq!(scene.objects().len(), 2);
}

#[test]
fn malformed_headers_chunks_json_padding_and_order_reject_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = make_fixture();
    let json = padded_json(&fixture.root);
    let bin = padded_bin(&fixture.bin);
    let valid = glb(&fixture.root, &fixture.bin);
    let mut cases = vec![
        ("empty", Vec::new()),
        ("short-header", valid[..11].to_vec()),
        ("no-json", chunks(&[])),
        (
            "bin-first",
            chunks(&[(BIN, bin.clone()), (JSON, json.clone())]),
        ),
        (
            "unknown-first",
            chunks(&[(UNKNOWN, vec![]), (JSON, json.clone())]),
        ),
        (
            "duplicate-json",
            chunks(&[(JSON, json.clone()), (JSON, json.clone())]),
        ),
        (
            "duplicate-bin",
            chunks(&[(JSON, json.clone()), (BIN, bin.clone()), (BIN, bin.clone())]),
        ),
        (
            "bin-third",
            chunks(&[(JSON, json.clone()), (UNKNOWN, vec![]), (BIN, bin.clone())]),
        ),
        ("json-unaligned", chunks(&[(JSON, vec![b' '; 3])])),
        (
            "bin-unaligned",
            chunks(&[(JSON, json.clone()), (BIN, vec![0; 3])]),
        ),
        ("invalid-utf8", chunks(&[(JSON, vec![0xff; 4])])),
        ("nul-json-padding", chunks(&[(JSON, b"{}\0\0".to_vec())])),
        ("two-json-values", chunks(&[(JSON, b"{}{}".to_vec())])),
    ];
    for (name, offset, value) in [
        ("wrong-magic", 0, 0),
        ("version-one", 4, 1),
        ("version-three", 4, 3),
        ("short-declared-file", 8, valid.len() as u32 - 4),
        ("long-declared-file", 8, valid.len() as u32 + 4),
        ("huge-declared-file", 8, u32::MAX),
        ("chunk-overflow", 12, u32::MAX - 3),
    ] {
        let mut bad = valid.clone();
        bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        cases.push((name, bad));
    }
    let mut trailing = valid.clone();
    trailing.extend_from_slice(&[1, 2, 3, 4]);
    let length = trailing.len() as u32;
    trailing[8..12].copy_from_slice(&length.to_le_bytes());
    cases.push(("short-extra-header", trailing));
    let mut truncated = valid[..valid.len() - 4].to_vec();
    let length = truncated.len() as u32;
    truncated[8..12].copy_from_slice(&length.to_le_bytes());
    cases.push(("truncated-chunk", truncated));
    assert_atomic_failures(dir.path(), cases);
}

#[test]
fn bin_mapping_padding_and_accessor_bounds_are_strict_and_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = make_fixture();
    let mut cases = vec![("missing-bin", chunks(&[(JSON, padded_json(&fixture.root))]))];
    let mut variant = |name, change: fn(&mut Value)| {
        let mut root = fixture.root.clone();
        change(&mut root);
        cases.push((name, glb(&root, &fixture.bin)));
    };
    variant("no-buffer-zero", |root| root["buffers"] = json!([]));
    variant("bin-with-uri", |root| {
        root["buffers"][0]["uri"] = json!("ignored.bin")
    });
    variant("bin-null-uri", |root| {
        root["buffers"][0]["uri"] = Value::Null
    });
    variant("bin-numeric-uri", |root| {
        root["buffers"][0]["uri"] = json!(7)
    });
    variant("uri-less-buffer-one", |root| {
        root["buffers"]
            .as_array_mut()
            .unwrap()
            .push(json!({"byteLength":4}))
    });
    variant("zero-declared-buffer", |root| {
        root["buffers"][0]["byteLength"] = json!(0)
    });
    variant("short-declared-buffer", |root| {
        root["buffers"][0]["byteLength"] = json!(4)
    });
    variant("long-declared-buffer", |root| {
        root["buffers"][0]["byteLength"] =
            json!(root["buffers"][0]["byteLength"].as_u64().unwrap() + 4)
    });
    variant("buffer-budget", |root| {
        root["buffers"][0]["byteLength"] = json!(256 * 1024 * 1024_u64 + 1)
    });
    variant("view-out-of-bounds", |root| {
        root["bufferViews"][0]["byteOffset"] = json!(u64::MAX - 4)
    });
    variant("accessor-out-of-bounds", |root| {
        root["accessors"][0]["byteOffset"] = json!(128)
    });
    variant("late-invalid-animation", |root| {
        root["animations"][0]["samplers"][0]["interpolation"] = json!("CUBICSPLINE")
    });
    variant("bad-asset-version", |root| {
        root["asset"]["version"] = json!("1.0")
    });
    for padding in 1..4 {
        let mut fixture = make_fixture();
        while (4 - fixture.bin.len() % 4) % 4 != padding {
            fixture.bin.push(0x41);
        }
        fixture.root["buffers"][0]["byteLength"] = json!(fixture.bin.len());
        let mut bin = padded_bin(&fixture.bin);
        *bin.last_mut().unwrap() = 0x20;
        cases.push((
            "nonzero-bin-padding",
            chunks(&[(JSON, padded_json(&fixture.root)), (BIN, bin)]),
        ));
    }
    let mut root = fixture.root.clone();
    let mut bin = fixture.bin.clone();
    while bin.len() % 4 != 1 {
        bin.push(0x41);
    }
    root["buffers"][0]["byteLength"] = json!(bin.len());
    // Framing padding cannot satisfy a geometry accessor: loaders trim it.
    root["bufferViews"][0] = json!({"buffer":0,"byteOffset":bin.len(),"byteLength":36});
    cases.push(("accessor-cannot-read-padding", glb(&root, &bin)));
    let mut bin = fixture.bin.clone();
    let offset = fixture.root["bufferViews"][3]["byteOffset"]
        .as_u64()
        .unwrap() as usize;
    bin[offset..offset + 2].copy_from_slice(&900_u16.to_le_bytes());
    cases.push(("late-invalid-triangle", glb(&fixture.root, &bin)));
    assert_atomic_failures(dir.path(), cases);
}

#[test]
fn json_only_glb_external_buffers_unknown_chunks_and_case_insensitive_extension_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixture = make_fixture();
    write(dir.path(), "geometry data.bin", &fixture.bin);
    fixture.root["buffers"][0]["uri"] = json!("geometry%20data.bin");
    let bytes = chunks(&[(JSON, padded_json(&fixture.root)), (UNKNOWN, vec![0x41; 8])]);
    let path = write(dir.path(), "JSON-only.GLB", &bytes);
    let (scene, report) = Scene::from_gltf(path).unwrap();
    assert!(report.warnings.is_empty());
    assert_eq!(scene.objects().len(), 1);
    fixture.root["buffers"][0]
        .as_object_mut()
        .unwrap()
        .remove("uri");
    let bytes = chunks(&[
        (JSON, padded_json(&fixture.root)),
        (BIN, padded_bin(&fixture.bin)),
        (UNKNOWN, vec![0x42; 4]),
    ]);
    let path = write(dir.path(), "unknown-after-bin.glb", &bytes);
    let (binary, report) = Scene::from_gltf(path).unwrap();
    assert!(report.warnings.is_empty());
    assert_eq!(scene.objects(), binary.objects());
}

#[test]
fn mixed_glb_buffers_keep_existing_local_uri_safety_and_image_warning_policy() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixture = make_fixture();
    fixture.root["buffers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"byteLength":4,"uri":"safe.bin"}));
    write(dir.path(), "safe.bin", &[0; 4]);
    let path = write(dir.path(), "mixed.glb", &glb(&fixture.root, &fixture.bin));
    assert_eq!(Scene::from_gltf(path).unwrap().0.objects().len(), 1);
    let mut cases = Vec::new();
    for uri in [
        "../escape.bin",
        "%2e%2e/escape.bin",
        "/absolute.bin",
        "C:/absolute.bin",
        "https://invalid.test/data",
        "safe.bin?query",
        "safe.bin#fragment",
        "safe%00.bin",
        "bad%xx.bin",
        "dir\\data.bin",
    ] {
        fixture.root["buffers"][1]["uri"] = json!(uri);
        cases.push(("unsafe-external-uri", glb(&fixture.root, &fixture.bin)));
    }
    assert_atomic_failures(dir.path(), cases);
    fixture.root["buffers"].as_array_mut().unwrap().pop();
    fixture.root["images"][0] = json!({"uri":"../escape.png"});
    let path = write(
        dir.path(),
        "unsafe-image.glb",
        &glb(&fixture.root, &fixture.bin),
    );
    let (scene, report) = Scene::from_gltf(path).unwrap();
    assert!(scene.managed_images().is_empty());
    assert!(scene.materials()["GLB paint"].base_color_texture.is_none());
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("not imported")));
}

#[test]
fn glb_triangle_modes_and_unindexed_primitives_use_existing_scene_importer() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixture = make_fixture();
    let mut expected = None;
    for mode in [4, 5, 6] {
        fixture.root["meshes"][0]["primitives"][0]["mode"] = json!(mode);
        for indexed in [true, false] {
            if indexed {
                fixture.root["meshes"][0]["primitives"][0]["indices"] = json!(3);
            } else {
                fixture.root["meshes"][0]["primitives"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("indices");
            }
            let path = write(
                dir.path(),
                "triangle-mode.glb",
                &glb(&fixture.root, &fixture.bin),
            );
            let scene = Scene::from_gltf(path).unwrap().0;
            let mesh = scene.object(ObjectId(1)).unwrap().mesh.clone();
            if let Some(expected) = &expected {
                assert_eq!(&mesh, expected);
            } else {
                expected = Some(mesh);
            }
        }
    }
}

#[test]
fn glb_linear_translation_rotation_and_scale_channels_share_the_existing_sampler() {
    let dir = tempfile::tempdir().unwrap();
    let mut fixture = make_fixture();
    let mut views = fixture.root["bufferViews"].as_array().unwrap().clone();
    let rotation = append(
        &mut fixture.bin,
        &mut views,
        &floats(&[0., 0., 0., 1., 0., 0., 1., 0.]),
    );
    let scale = append(
        &mut fixture.bin,
        &mut views,
        &floats(&[1., 1., 1., 2., 2., 2.]),
    );
    fixture.root["bufferViews"] = json!(views);
    fixture.root["buffers"][0]["byteLength"] = json!(fixture.bin.len());
    let accessors = fixture.root["accessors"].as_array_mut().unwrap();
    accessors.push(json!({"bufferView":rotation,"componentType":5126,"count":2,"type":"VEC4"}));
    accessors.push(json!({"bufferView":scale,"componentType":5126,"count":2,"type":"VEC3"}));
    fixture.root["animations"] = json!([{
        "samplers":[
            {"input":4,"output":5,"interpolation":"LINEAR"},
            {"input":4,"output":6,"interpolation":"LINEAR"},
            {"input":4,"output":7,"interpolation":"LINEAR"}
        ],
        "channels":[
            {"sampler":0,"target":{"node":1,"path":"translation"}},
            {"sampler":1,"target":{"node":1,"path":"rotation"}},
            {"sampler":2,"target":{"node":1,"path":"scale"}}
        ]
    }]);
    let path = write(
        dir.path(),
        "linear-trs.glb",
        &glb(&fixture.root, &fixture.bin),
    );
    let (scene, report) = Scene::from_gltf(path).unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("Euler interpolation")));
    let object = scene.object(report.object_ids[0]).unwrap();
    assert_eq!(object.transform_keyframes.len(), 2);
    let last = &object.transform_keyframes[1];
    assert_eq!(last.interpolation, Interpolation::Linear);
    near(last.transform.translation, [5., -3., 2.]);
    near(last.transform.scale, [2.; 3]);
    near(
        last.transform.matrix().transform_point3(Vec3::X).to_array(),
        [3., -3., 2.],
    );
    near(
        object.transform_at(15.).unwrap().translation,
        [4.5, -1.5, 1.],
    );
    near(object.transform_at(15.).unwrap().scale, [1.5; 3]);
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    for chunk in bytes.chunks(3) {
        let word = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            result.push(if index > chunk.len() {
                '='
            } else {
                TABLE[((word >> shift) & 63) as usize] as char
            });
        }
    }
    result
}

#[test]
fn json_only_glb_data_uri_and_json_whitespace_preserve_binary_scene_parity() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = make_fixture();
    let path = write(
        dir.path(),
        "internal.glb",
        &glb(&fixture.root, &fixture.bin),
    );
    let mut internal = Scene::default();
    let mut embedded = internal.clone();
    internal.import_gltf(path).unwrap();
    let mut root = fixture.root;
    root["buffers"][0]["uri"] = json!(format!(
        "data:application/octet-stream;base64,{}",
        base64(&fixture.bin)
    ));
    let mut json = serde_json::to_vec_pretty(&root).unwrap();
    // These bytes are valid JSON whitespace, followed by actual space padding.
    json.extend_from_slice(b"\r\n\t");
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let path = write(dir.path(), "embedded.glb", &chunks(&[(JSON, json)]));
    embedded.import_gltf(path).unwrap();
    assert_eq!(internal.objects(), embedded.objects());
    assert_eq!(internal.managed_images(), embedded.managed_images());
    assert_eq!(internal.digest().unwrap(), embedded.digest().unwrap());
}

#[test]
fn glb_export_uses_the_shared_scene_export_api() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("supported.glb");
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Cube".into(),
            size: 2.,
        })
        .unwrap();
    let before = scene.summary().unwrap();
    let report = scene.export_gltf(&path).unwrap();
    assert_eq!(report.object_count, 1);
    assert!(path.exists());
    assert_eq!(scene.summary().unwrap(), before);
    let (imported, report) = Scene::from_gltf(path).unwrap();
    assert_eq!(report.object_count, 1);
    assert_eq!(imported.objects().len(), 1);
}
