//! GLB exports are inspected independently of EZEE's container/accessor parser.
use ezee_core::{
    Command, ComponentId, EvaluationTarget, FaceUv, Interpolation, Material, ObjectId, Scene,
    ShapeKeyVertex, TextureColorSpace, TextureRef, Transform, TransformKeyframe,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

struct BinaryDocument {
    root: Value,
    binary: Vec<u8>,
}

fn inspect_glb(path: &Path) -> BinaryDocument {
    let bytes = fs::read(path).unwrap();
    let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    assert_eq!(&bytes[..4], b"glTF");
    assert_eq!(word(4), 2);
    assert_eq!(word(8) as usize, bytes.len());
    assert_eq!(word(16), 0x4e4f_534a);
    let json_length = word(12) as usize;
    assert_eq!(json_length % 4, 0);
    let json_end = 20 + json_length;
    let json_bytes = &bytes[20..json_end];
    let mut stream = serde_json::Deserializer::from_slice(json_bytes).into_iter::<Value>();
    let root = stream.next().unwrap().unwrap();
    assert!(json_bytes[stream.byte_offset()..]
        .iter()
        .all(|byte| *byte == b' '));
    let binary = if json_end == bytes.len() {
        assert!(root.get("buffers").is_none());
        Vec::new()
    } else {
        assert_eq!(word(json_end + 4), 0x004e_4942);
        let bin_length = word(json_end) as usize;
        assert_eq!(bin_length % 4, 0);
        assert_eq!(json_end + 8 + bin_length, bytes.len());
        assert_eq!(root["buffers"].as_array().unwrap().len(), 1);
        assert!(root["buffers"][0].get("uri").is_none());
        let declared = root["buffers"][0]["byteLength"].as_u64().unwrap() as usize;
        assert!(declared > 0 && bin_length >= declared && bin_length - declared <= 3);
        let payload = &bytes[json_end + 8..];
        assert!(payload[declared..].iter().all(|byte| *byte == 0));
        payload[..declared].to_vec()
    };
    for view in root["bufferViews"].as_array().into_iter().flatten() {
        assert_eq!(view["buffer"], 0);
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let length = view["byteLength"].as_u64().unwrap() as usize;
        assert_eq!(offset % 4, 0);
        assert!(offset + length <= binary.len());
    }
    BinaryDocument { root, binary }
}

fn view_bytes<'a>(root: &Value, binary: &'a [u8], index: usize) -> &'a [u8] {
    let view = &root["bufferViews"][index];
    assert_eq!(view["buffer"], 0);
    let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let length = view["byteLength"].as_u64().unwrap() as usize;
    &binary[offset..offset + length]
}

fn accessor(root: &Value, binary: &[u8], index: usize) -> Vec<f64> {
    let data = &root["accessors"][index];
    let bytes = view_bytes(root, binary, data["bufferView"].as_u64().unwrap() as usize);
    let components = match data["type"].as_str().unwrap() {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        kind => panic!("unexpected accessor {kind}"),
    };
    let count = data["count"].as_u64().unwrap() as usize * components;
    let offset = data["byteOffset"].as_u64().unwrap_or(0) as usize;
    assert_eq!(offset + count * 4, bytes.len());
    bytes[offset..]
        .chunks_exact(4)
        .map(|bytes| match data["componentType"].as_u64().unwrap() {
            5126 => f64::from(f32::from_le_bytes(bytes.try_into().unwrap())),
            5125 => f64::from(u32::from_le_bytes(bytes.try_into().unwrap())),
            kind => panic!("unexpected component {kind}"),
        })
        .collect()
}

fn decode_base64(uri: &str) -> Vec<u8> {
    let encoded = uri.split_once(',').unwrap().1.as_bytes();
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut decoded = Vec::new();
    for chunk in encoded.chunks_exact(4) {
        let mut word = 0_u32;
        for byte in chunk {
            word = (word << 6)
                | if *byte == b'=' {
                    0
                } else {
                    alphabet.iter().position(|value| value == byte).unwrap() as u32
                };
        }
        decoded.push((word >> 16) as u8);
        if chunk[2] != b'=' {
            decoded.push((word >> 8) as u8);
        }
        if chunk[3] != b'=' {
            decoded.push(word as u8);
        }
    }
    decoded
}

fn normalized(mut root: Value, binary: &[u8]) -> Value {
    if let Some(accessors) = root["accessors"].as_array().cloned() {
        for (index, mut data) in accessors.into_iter().enumerate() {
            let values = accessor(&root, binary, index);
            data.as_object_mut().unwrap().remove("bufferView");
            data.as_object_mut().unwrap().remove("byteOffset");
            data["decoded"] = json!(values);
            root["accessors"][index] = data;
        }
    }
    if let Some(images) = root["images"].as_array().cloned() {
        for (index, mut image) in images.into_iter().enumerate() {
            let bytes = if let Some(uri) = image["uri"].as_str() {
                decode_base64(uri)
            } else {
                view_bytes(
                    &root,
                    binary,
                    image["bufferView"].as_u64().unwrap() as usize,
                )
                .to_vec()
            };
            image.as_object_mut().unwrap().remove("uri");
            image.as_object_mut().unwrap().remove("bufferView");
            image["encoded"] = json!(bytes);
            root["images"][index] = image;
        }
    }
    root.as_object_mut().unwrap().remove("buffers");
    root.as_object_mut().unwrap().remove("bufferViews");
    root
}

fn assert_parity(scene: &Scene, directory: &Path, name: &str) -> BinaryDocument {
    let gltf = directory.join(format!("{name}.gltf"));
    let glb = directory.join(format!("{name}.GLB"));
    let mut first = serde_json::to_value(scene.export_gltf(&gltf).unwrap()).unwrap();
    let mut second = serde_json::to_value(scene.export_gltf(&glb).unwrap()).unwrap();
    first["path"] = Value::Null;
    second["path"] = Value::Null;
    assert_eq!(first, second);
    let json: Value = serde_json::from_slice(&fs::read(gltf).unwrap()).unwrap();
    let bytes = decode_base64(json["buffers"][0]["uri"].as_str().unwrap());
    let binary = inspect_glb(&glb);
    assert_eq!(
        normalized(json, &bytes),
        normalized(binary.root.clone(), &binary.binary)
    );
    binary
}

fn textured_scene(directory: &Path) -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Portable export".into(),
            size: 2.,
        })
        .unwrap();
    scene
        .execute(Command::UvBoxProject {
            object_id: ObjectId(1),
            tiles_per_meter: 0.5,
        })
        .unwrap();
    image::RgbaImage::from_raw(
        2,
        2,
        vec![
            0, 64, 128, 255, 255, 128, 64, 255, 64, 255, 0, 255, 128, 0, 255, 255,
        ],
    )
    .unwrap()
    .save(directory.join("texture.png"))
    .unwrap();
    for name in ["Paint", "Shared image"] {
        scene
            .execute(Command::CreateMaterial {
                material: Material {
                    name: name.into(),
                    base_color: [0.2, 0.4, 0.8, 1.],
                    metallic: 0.35,
                    roughness: 0.3,
                    base_color_texture: Some(TextureRef {
                        path: "texture.png".into(),
                        color_space: TextureColorSpace::Linear,
                    }),
                    ..Default::default()
                },
            })
            .unwrap();
    }
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Paint".into(),
        })
        .unwrap();
    scene
        .execute(Command::Transform {
            object_id: ObjectId(1),
            transform: Transform {
                translation: [1., 2., 3.],
                rotation_degrees: [5., 10., 15.],
                scale: [1., 2., 1.],
            },
        })
        .unwrap();
    for (frame, translation) in [(0., [1., 2., 3.]), (24., [3., 4., 5.])] {
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame,
                    transform: Transform {
                        translation,
                        rotation_degrees: [0., 0., 30.],
                        scale: [1., 2., 1.],
                    },
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
    }
    scene.execute(Command::SetFrame { frame: 12. }).unwrap();
    scene.save_as(directory.join("source.ezee")).unwrap();
    scene
}

#[test]
fn binary_export_has_independent_framing_embedded_png_geometry_trs_camera_and_lights() {
    let directory = tempfile::tempdir().unwrap();
    let scene = textured_scene(directory.path());
    let before = serde_json::to_value(&scene).unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let document = assert_parity(&scene, directory.path(), "portable");
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert_eq!(
        document.root["images"].as_array().unwrap().len(),
        1,
        "deduplicated PNG"
    );
    assert!(!fs::read(directory.path().join("portable.GLB"))
        .unwrap()
        .windows(5)
        .any(|bytes| bytes == b"data:"));
    let image = &document.root["images"][0];
    assert!(image.get("uri").is_none());
    assert_eq!(image["mimeType"], "image/png");
    let png = view_bytes(
        &document.root,
        &document.binary,
        image["bufferView"].as_u64().unwrap() as usize,
    );
    let pixels = image::load_from_memory(png).unwrap().into_rgba8();
    assert_eq!(pixels.dimensions(), (2, 2));
    let convert =
        |value: u8| (ezee_core::linear_to_srgb(f32::from(value) / 255.) * 255.).round() as u8;
    assert_eq!(
        pixels.get_pixel(0, 0).0,
        [convert(64), 255, 0, 255],
        "sRGB conversion and vertical flip"
    );
    let primitive = &document.root["meshes"][0]["primitives"][0];
    let positions = accessor(
        &document.root,
        &document.binary,
        primitive["attributes"]["POSITION"].as_u64().unwrap() as usize,
    );
    let indices = accessor(
        &document.root,
        &document.binary,
        primitive["indices"].as_u64().unwrap() as usize,
    );
    assert_eq!(positions.len(), 36 * 3);
    assert_eq!(indices, (0..36).map(f64::from).collect::<Vec<_>>());
    let paths: Vec<_> = document.root["animations"][0]["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|channel| channel["target"]["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["translation", "rotation", "scale"]);
    for sampler in document.root["animations"][0]["samplers"]
        .as_array()
        .unwrap()
    {
        assert_eq!(
            accessor(
                &document.root,
                &document.binary,
                sampler["input"].as_u64().unwrap() as usize
            ),
            [0., 1.]
        );
    }
    assert_eq!(document.root["cameras"].as_array().unwrap().len(), 1);
    assert_eq!(
        document.root["extensions"]["KHR_lights_punctual"]["lights"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let conversion = document.root["nodes"].as_array().unwrap().last().unwrap();
    assert_eq!(conversion["name"], "EZEE Z-up to glTF Y-up");
    assert_eq!(conversion["children"].as_array().unwrap().len(), 3);
}

#[test]
fn nonmorph_binary_export_reimports_like_json_with_history_and_source_free_images() {
    let directory = tempfile::tempdir().unwrap();
    let scene = textured_scene(directory.path());
    assert_parity(&scene, directory.path(), "roundtrip");
    let mut json_scene = Scene::default();
    let mut glb_scene = json_scene.clone();
    json_scene
        .import_gltf(directory.path().join("roundtrip.gltf"))
        .unwrap();
    let before = glb_scene.digest().unwrap();
    glb_scene
        .import_gltf(directory.path().join("roundtrip.GLB"))
        .unwrap();
    assert_eq!(json_scene.objects(), glb_scene.objects());
    assert_eq!(json_scene.digest().unwrap(), glb_scene.digest().unwrap());
    assert_eq!(json_scene.managed_images(), glb_scene.managed_images());
    let after = glb_scene.digest().unwrap();
    let log = glb_scene.command_log_file().unwrap();
    glb_scene.undo().unwrap();
    assert_eq!(glb_scene.digest().unwrap(), before);
    glb_scene.redo().unwrap();
    assert_eq!(glb_scene.digest().unwrap(), after);
    fs::remove_file(directory.path().join("roundtrip.GLB")).unwrap();
    fs::remove_file(directory.path().join("texture.png")).unwrap();
    assert_eq!(log.replay().unwrap().digest().unwrap(), after);
    glb_scene
        .save_as(directory.path().join("portable.ezee"))
        .unwrap();
    let opened = Scene::open(directory.path().join("portable.ezee")).unwrap();
    assert_eq!(opened.digest().unwrap(), after);
    assert!(opened
        .load_assets()
        .diagnostics
        .iter()
        .all(|entry| entry.status == "ready"));
    let reexport = directory.path().join("managed-image.glb");
    assert!(opened.export_gltf(&reexport).unwrap().warnings.is_empty());
    assert_eq!(
        inspect_glb(&reexport).root["images"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn binary_export_keeps_material_slot_splits_render_modifier_levels_and_hidden_filtering() {
    let directory = tempfile::tempdir().unwrap();
    let mut scene = textured_scene(directory.path());
    for material in ["Paint", "Shared image"] {
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(1),
                material: material.into(),
            })
            .unwrap();
    }
    scene
        .execute(Command::AssignFaceMaterial {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(10)],
            slot: 1,
        })
        .unwrap();
    scene
        .execute(Command::AddSubdivision {
            object_id: ObjectId(1),
            name: "Render subdivision".into(),
            levels: 0,
            render_levels: 1,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "Hidden source".into(),
            size: 3.,
        })
        .unwrap();
    scene
        .execute(Command::Hide {
            object_id: ObjectId(2),
            hidden: true,
        })
        .unwrap();
    let document = assert_parity(&scene, directory.path(), "slots-render-hidden");
    assert_eq!(document.root["meshes"].as_array().unwrap().len(), 1);
    assert!(!document.root["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|node| node["name"] == "Hidden source"));
    let primitives = document.root["meshes"][0]["primitives"].as_array().unwrap();
    assert_eq!(primitives.len(), 2);
    assert_ne!(primitives[0]["material"], primitives[1]["material"]);
    let exported_triangles: usize = primitives
        .iter()
        .map(|primitive| {
            accessor(
                &document.root,
                &document.binary,
                primitive["attributes"]["POSITION"].as_u64().unwrap() as usize,
            )
            .len()
                / 9
        })
        .sum();
    let object = scene.object(ObjectId(1)).unwrap();
    let render = object
        .evaluate_at(EvaluationTarget::Render, scene.current_frame)
        .unwrap();
    let viewport = object
        .evaluate_at(EvaluationTarget::Viewport, scene.current_frame)
        .unwrap();
    assert_eq!(
        exported_triangles,
        render.triangles_renderable().unwrap().len()
    );
    assert!(exported_triangles > viewport.triangles_renderable().unwrap().len());
}

fn add_shapes(scene: &mut Scene, interpolation: Interpolation) {
    for (name, ids, offset, frames) in [
        ("Lift", vec![5, 6, 7, 8], 0.6, [0., 24.]),
        ("Lower", vec![1, 2, 3, 4], -0.4, [6., 18.]),
    ] {
        scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: name.into(),
            })
            .unwrap();
        let object = scene.object(ObjectId(1)).unwrap();
        let shape_key_id = object.shape_keys.last().unwrap().id;
        let vertices = ids
            .into_iter()
            .map(|id| {
                let mut position = object.mesh.vertex(ComponentId(id)).unwrap().position;
                position[2] += offset;
                ShapeKeyVertex {
                    vertex_id: ComponentId(id),
                    position,
                }
            })
            .collect();
        scene
            .execute(Command::SetShapeKeyVertices {
                object_id: ObjectId(1),
                shape_key_id,
                vertices,
            })
            .unwrap();
        for (frame, weight) in [(frames[0], 0.), (frames[1], 1.)] {
            scene
                .execute(Command::SetShapeKeyKeyframe {
                    object_id: ObjectId(1),
                    shape_key_id,
                    frame,
                    weight,
                    interpolation,
                })
                .unwrap();
        }
    }
}

#[test]
fn binary_morph_targets_normals_and_weight_tracks_match_native_and_json() {
    let directory = tempfile::tempdir().unwrap();
    for interpolation in [Interpolation::Linear, Interpolation::Step] {
        let mut scene = textured_scene(directory.path());
        add_shapes(&mut scene, interpolation);
        let name = if interpolation == Interpolation::Linear {
            "linear-morph"
        } else {
            "step-morph"
        };
        let document = assert_parity(&scene, directory.path(), name);
        let mesh = &document.root["meshes"][0];
        assert_eq!(mesh["extras"]["targetNames"], json!(["Lift", "Lower"]));
        assert_eq!(mesh["weights"].as_array().unwrap().len(), 2);
        let primitive = &mesh["primitives"][0];
        let basis = accessor(
            &document.root,
            &document.binary,
            primitive["attributes"]["POSITION"].as_u64().unwrap() as usize,
        );
        let targets = primitive["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 2);
        let mut current = basis;
        for (index, target) in targets.iter().enumerate() {
            let delta = accessor(
                &document.root,
                &document.binary,
                target["POSITION"].as_u64().unwrap() as usize,
            );
            let normals = accessor(
                &document.root,
                &document.binary,
                target["NORMAL"].as_u64().unwrap() as usize,
            );
            assert_eq!(delta.len(), current.len());
            assert_eq!(normals.len(), current.len());
            let weight = mesh["weights"][index].as_f64().unwrap();
            for (current, delta) in current.iter_mut().zip(delta) {
                *current += weight * delta;
            }
        }
        let native = scene
            .object(ObjectId(1))
            .unwrap()
            .evaluate_at(EvaluationTarget::Render, scene.current_frame)
            .unwrap();
        let expected: Vec<_> = native
            .triangles_renderable()
            .unwrap()
            .iter()
            .flat_map(|triangle| triangle.positions.into_iter().flatten().map(f64::from))
            .collect();
        assert_eq!(current.len(), expected.len());
        for (a, b) in current.iter().zip(expected) {
            assert!((a - b).abs() < 2e-5);
        }
        let animation = &document.root["animations"][0];
        assert_eq!(animation["channels"].as_array().unwrap().len(), 4);
        let weights = animation["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|channel| channel["target"]["path"] == "weights")
            .unwrap();
        let sampler = &animation["samplers"][weights["sampler"].as_u64().unwrap() as usize];
        assert_eq!(
            sampler["interpolation"],
            if interpolation == Interpolation::Linear {
                "LINEAR"
            } else {
                "STEP"
            }
        );
        assert_eq!(
            accessor(
                &document.root,
                &document.binary,
                sampler["input"].as_u64().unwrap() as usize
            ),
            [0., 0.25, 0.75, 1.]
        );
        assert_eq!(
            accessor(
                &document.root,
                &document.binary,
                sampler["output"].as_u64().unwrap() as usize
            )
            .len(),
            8
        );
        assert!(
            Scene::from_gltf(directory.path().join(format!("{name}.GLB"))).is_err(),
            "morph import remains explicit"
        );
    }
}

#[test]
fn binary_material_uv_splits_and_explicit_missing_asset_fallbacks_match_json() {
    let directory = tempfile::tempdir().unwrap();
    let mut scene = textured_scene(directory.path());
    scene
        .execute(Command::UvClear {
            object_id: ObjectId(1),
        })
        .unwrap();
    scene
        .execute(Command::UvSet {
            object_id: ObjectId(1),
            faces: vec![FaceUv {
                face_id: ComponentId(9),
                corners: vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            }],
        })
        .unwrap();
    let document = assert_parity(&scene, directory.path(), "partial-uv");
    assert_eq!(
        document.root["meshes"][0]["primitives"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(document.root["materials"]
        .as_array()
        .unwrap()
        .iter()
        .any(|material| material["name"] == "Paint (without UV0)"));
    fs::remove_file(directory.path().join("texture.png")).unwrap();
    let document = assert_parity(&scene, directory.path(), "missing-image");
    assert!(document.root.get("images").is_none());
    let report = scene
        .export_gltf(directory.path().join("warning.glb"))
        .unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("factor-only")));
}

#[test]
fn binary_incompatible_morph_stack_bakes_render_geometry_with_the_existing_warning() {
    let directory = tempfile::tempdir().unwrap();
    let mut scene = textured_scene(directory.path());
    add_shapes(&mut scene, Interpolation::Linear);
    scene
        .execute(Command::AddBevel {
            object_id: ObjectId(1),
            name: "Render bevel".into(),
            width: 0.1,
            segments: 1,
            profile: 0.5,
            edge_mask: vec![],
            vertex_mask: vec![],
        })
        .unwrap();
    let document = assert_parity(&scene, directory.path(), "baked-shape");
    assert!(document.root["meshes"][0]["primitives"][0]
        .get("targets")
        .is_none());
    let report = scene
        .export_gltf(directory.path().join("fallback.glb"))
        .unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("shape") && warning.contains("baked")));
}

#[test]
fn camera_only_binary_export_omits_empty_bin_and_optional_empty_arrays() {
    let directory = tempfile::tempdir().unwrap();
    let scene = Scene::default();
    let path = directory.path().join("camera-only.glb");
    let report = scene.export_gltf(&path).unwrap();
    assert_eq!(report.mesh_count, 0);
    let document = inspect_glb(&path);
    assert!(document.binary.is_empty());
    for key in ["buffers", "bufferViews", "accessors", "meshes", "materials"] {
        assert!(document.root.get(key).is_none(), "empty optional {key}");
    }
    assert_eq!(document.root["cameras"].as_array().unwrap().len(), 1);
}

#[test]
fn failed_binary_exports_preserve_existing_outputs_history_and_leave_no_temporary_files() {
    let directory = tempfile::tempdir().unwrap();
    let mut scene = textured_scene(directory.path());
    let target = directory.path().join("protected.glb");
    fs::write(&target, b"retained output").unwrap();
    let before = serde_json::to_value(&scene).unwrap();
    let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
    let invalid = directory.path().join("unsupported.bin");
    assert!(scene.export_gltf(&invalid).is_err());
    assert!(!invalid.exists());
    let blocked = directory.path().join("directory.glb");
    fs::create_dir(&blocked).unwrap();
    let count = fs::read_dir(directory.path()).unwrap().count();
    assert!(scene.export_gltf(&blocked).is_err());
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), count);
    assert_eq!(serde_json::to_value(&scene).unwrap(), before);
    assert_eq!(
        serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    scene.render_settings.width = 0;
    assert!(scene.export_gltf(&target).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"retained output");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), count);
    scene.render_settings.width = 640;
    scene.export_gltf(&target).unwrap();
    inspect_glb(&target);
}

fn emission_scene(color: [f32; 3], strength: f32) -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "Legacy ordinary emitter".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateMaterial {
            material: Material {
                name: "Ordinary emission".into(),
                base_color: [0.1, 0.2, 0.4, 1.0],
                metallic: 0.2,
                roughness: 0.4,
                emission_color: color,
                emission_strength: strength,
                ..Default::default()
            },
        })
        .unwrap();
    scene
        .execute(Command::AssignMaterial {
            object_id: ObjectId(1),
            material: "Ordinary emission".into(),
        })
        .unwrap();
    scene
}

#[test]
fn ordinary_json_emission_preserves_the_previous_verified_export_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let scene = emission_scene([0.2, 0.4, 0.5], 2.0);
    let path = directory.path().join("ordinary.gltf");
    scene.export_gltf(&path).unwrap();
    // Captured from the previous verified ezee.exe, before the HDR extension.
    // Generator versions are independent of this serialization contract.
    let expected = LEGACY_ORDINARY_GLTF.replace(
        "EZEE 3D 0.1.0",
        &format!("EZEE 3D {}", env!("CARGO_PKG_VERSION")),
    );
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    let root: Value = serde_json::from_str(&expected).unwrap();
    assert_eq!(root["extensionsUsed"], json!(["KHR_lights_punctual"]));
    assert!(root["materials"][0].get("extensions").is_none());
}

#[test]
fn hdr_emission_exports_standard_extension_and_round_trips_both_containers() {
    let directory = tempfile::tempdir().unwrap();
    for (case, color, strength) in [
        ("bright", [1.0, 0.3, 0.06], 8.0),
        ("dim-factor", [0.1, 0.025, 0.0], 80.0),
        ("native-bound", [1.0, 0.5, 0.125], 100_000.0),
    ] {
        let scene = emission_scene(color, strength);
        let before = serde_json::to_value(&scene).unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let document = assert_parity(&scene, directory.path(), case);
        let material = &document.root["materials"][0];
        let peak = color.into_iter().fold(0.0_f32, f32::max) * strength;
        assert_eq!(
            material["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
            json!(peak)
        );
        let factors = material["emissiveFactor"].as_array().unwrap();
        assert!(factors
            .iter()
            .all(|factor| (0.0..=1.0).contains(&factor.as_f64().unwrap())));
        assert_eq!(
            factors
                .iter()
                .map(|factor| factor.as_f64().unwrap())
                .fold(0.0_f64, f64::max),
            1.0
        );
        assert_eq!(
            document.root["extensionsUsed"],
            json!(["KHR_lights_punctual", "KHR_materials_emissive_strength"])
        );
        assert!(document.root.get("extensionsRequired").is_none());
        for extension in ["gltf", "GLB"] {
            let (imported, report) =
                Scene::from_gltf(directory.path().join(format!("{case}.{extension}"))).unwrap();
            assert!(report
                .warnings
                .iter()
                .all(|warning| !warning.contains("emissive")));
            let actual = &imported.materials()["Ordinary emission"];
            for (channel, emitted) in color.into_iter().zip(actual.emission_color) {
                let expected = channel * strength;
                let actual = emitted * actual.emission_strength;
                assert!((actual - expected).abs() <= 1e-5 * expected.max(1.0));
            }
        }
        assert_eq!(serde_json::to_value(&scene).unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
    }
}

fn write_emission_document(path: &Path, mut root: Value) {
    if path.extension().unwrap() == "gltf" {
        fs::write(path, serde_json::to_vec(&root).unwrap()).unwrap();
        return;
    }
    let mut binary = decode_base64(root["buffers"][0]["uri"].as_str().unwrap());
    root["buffers"][0].as_object_mut().unwrap().remove("uri");
    let mut json = serde_json::to_vec(&root).unwrap();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    while binary.len() % 4 != 0 {
        binary.push(0);
    }
    let mut bytes = b"glTF".to_vec();
    bytes.extend_from_slice(&2_u32.to_le_bytes());
    bytes.extend_from_slice(&((28 + json.len() + binary.len()) as u32).to_le_bytes());
    bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"JSON");
    bytes.extend(json);
    bytes.extend_from_slice(&(binary.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"BIN\0");
    bytes.extend(binary);
    fs::write(path, bytes).unwrap();
}

fn declared_emission_document() -> Value {
    let mut root: Value = serde_json::from_str(LEGACY_ORDINARY_GLTF).unwrap();
    root["asset"]["generator"] = json!("Independent fixture");
    root["extensionsUsed"] = json!(["KHR_lights_punctual", "KHR_materials_emissive_strength"]);
    root["extensionsRequired"] = json!(["KHR_materials_emissive_strength"]);
    root["materials"][0]["emissiveFactor"] = json!([1.0, 0.5, 0.25]);
    root["materials"][0]["extensions"] = json!({
        "KHR_materials_emissive_strength": {"emissiveStrength": 8.0}
    });
    root
}

#[test]
fn imported_emissive_strength_defaults_zero_and_large_representable_factors_are_supported() {
    let directory = tempfile::tempdir().unwrap();
    for (case, factor, extension, expected) in [
        (
            "default",
            json!([1.0, 0.5, 0.25]),
            json!({}),
            [1.0, 0.5, 0.25],
        ),
        (
            "zero",
            json!([1.0, 0.5, 0.25]),
            json!({"emissiveStrength": 0.0}),
            [0.0; 3],
        ),
        (
            "large-fit",
            json!([0.1, 0.05, 0.0]),
            json!({"emissiveStrength": 200_000.0}),
            [20_000.0, 10_000.0, 0.0],
        ),
        (
            "large-black",
            json!([0.0, 0.0, 0.0]),
            json!({"emissiveStrength": 1e300}),
            [0.0; 3],
        ),
    ] {
        let mut root = declared_emission_document();
        root["materials"][0]["emissiveFactor"] = factor;
        root["materials"][0]["extensions"]["KHR_materials_emissive_strength"] = extension;
        for suffix in ["gltf", "glb"] {
            let path = directory.path().join(format!("{case}.{suffix}"));
            write_emission_document(&path, root.clone());
            let (scene, report) = Scene::from_gltf(path).unwrap();
            assert!(report
                .warnings
                .iter()
                .all(|warning| !warning.contains("emissive")));
            let material = &scene.materials()["Ordinary emission"];
            assert!(material.emission_strength <= 100_000.0);
            for (channel, expected) in expected.into_iter().enumerate() {
                let actual = material.emission_color[channel] * material.emission_strength;
                assert!((actual - expected).abs() <= 1e-5 * expected.max(1.0));
            }
        }
    }
}

#[test]
fn invalid_emissive_and_required_extension_data_reject_both_containers_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let original = declared_emission_document();
    let mut invalid = Vec::new();
    for factor in [
        json!([1.01, 0.0, 0.0]),
        json!([-0.1, 0.0, 0.0]),
        json!(["1", 0.0, 0.0]),
        json!([1.0, 0.0]),
        json!(null),
    ] {
        let mut root = original.clone();
        root["materials"][0]["emissiveFactor"] = factor;
        invalid.push(root);
    }
    for extension in [
        json!({"emissiveStrength": -1.0}),
        json!({"emissiveStrength": "8"}),
        json!({"emissiveStrength": null}),
        json!({"emissiveStrength": 100_001.0}),
        json!({"emissiveStrength": 1e300}),
        json!(8),
        json!(null),
        json!({"emissiveStrenght": 8.0}),
    ] {
        let mut root = original.clone();
        root["materials"][0]["extensions"]["KHR_materials_emissive_strength"] = extension;
        invalid.push(root);
    }
    for (key, value) in [
        ("extensionsRequired", json!(["VENDOR_unknown"])),
        ("extensionsRequired", json!([8])),
        ("extensionsRequired", json!({})),
        (
            "extensionsRequired",
            json!([
                "KHR_materials_emissive_strength",
                "KHR_materials_emissive_strength"
            ]),
        ),
        ("extensionsUsed", json!(["KHR_lights_punctual"])),
        ("extensionsUsed", json!(["KHR_lights_punctual", 8])),
        ("extensionsUsed", json!({})),
    ] {
        let mut root = original.clone();
        root[key] = value;
        invalid.push(root);
    }
    let mut unknown_required = original.clone();
    unknown_required["extensionsUsed"]
        .as_array_mut()
        .unwrap()
        .push(json!("VENDOR_unknown"));
    unknown_required["extensionsRequired"] = json!(["VENDOR_unknown"]);
    invalid.push(unknown_required);
    let mut undeclared = original.clone();
    undeclared["extensionsUsed"] = json!(["KHR_lights_punctual"]);
    undeclared["extensionsRequired"]
        .as_array_mut()
        .unwrap()
        .clear();
    invalid.push(undeclared);
    // An EZEE generator label cannot whitelist invalid raw HDR factors.
    let mut old_ezee = original.clone();
    old_ezee["asset"]["generator"] = json!("EZEE 3D 0.1.0");
    old_ezee["materials"][0]["emissiveFactor"] = json!([8.0, 2.0, 0.5]);
    invalid.push(old_ezee);
    for (index, root) in invalid.into_iter().enumerate() {
        for suffix in ["gltf", "glb"] {
            let path = directory.path().join(format!("invalid-{index}.{suffix}"));
            write_emission_document(&path, root.clone());
            let mut scene = emission_scene([0.2, 0.4, 0.5], 2.0);
            let before = serde_json::to_value(&scene).unwrap();
            let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            assert!(
                scene.import_gltf(&path).is_err(),
                "invalid case {index} {suffix}"
            );
            assert_eq!(serde_json::to_value(&scene).unwrap(), before);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
    }
    let mut optional = original;
    optional["extensionsUsed"]
        .as_array_mut()
        .unwrap()
        .push(json!("VENDOR_optional"));
    optional["extensionsRequired"]
        .as_array_mut()
        .unwrap()
        .clear();
    let path = directory.path().join("optional.gltf");
    write_emission_document(&path, optional);
    let (_, report) = Scene::from_gltf(path).unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("VENDOR_optional")));
}

// Golden JSON from the verified pre-HDR exporter (2026-11-11).
const LEGACY_ORDINARY_GLTF: &str = r####"{
  "accessors": [
    {
      "bufferView": 0,
      "componentType": 5126,
      "count": 36,
      "max": [
        1.0,
        1.0,
        1.0
      ],
      "min": [
        -1.0,
        -1.0,
        -1.0
      ],
      "type": "VEC3"
    },
    {
      "bufferView": 1,
      "componentType": 5126,
      "count": 36,
      "max": [
        1.0,
        1.0,
        1.0
      ],
      "min": [
        -1.0,
        -1.0,
        -1.0
      ],
      "type": "VEC3"
    },
    {
      "bufferView": 2,
      "componentType": 5125,
      "count": 36,
      "type": "SCALAR"
    }
  ],
  "asset": {
    "generator": "EZEE 3D 0.1.0",
    "version": "2.0"
  },
  "bufferViews": [
    {
      "buffer": 0,
      "byteLength": 432,
      "byteOffset": 0,
      "target": 34962
    },
    {
      "buffer": 0,
      "byteLength": 432,
      "byteOffset": 432,
      "target": 34962
    },
    {
      "buffer": 0,
      "byteLength": 144,
      "byteOffset": 864,
      "target": 34963
    }
  ],
  "buffers": [
    {
      "byteLength": 1008,
      "uri": "data:application/octet-stream;base64,AACAvwAAgL8AAIC/AACAvwAAgD8AAIC/AACAPwAAgD8AAIC/AACAvwAAgL8AAIC/AACAPwAAgD8AAIC/AACAPwAAgL8AAIC/AACAvwAAgL8AAIA/AACAPwAAgL8AAIA/AACAPwAAgD8AAIA/AACAvwAAgL8AAIA/AACAPwAAgD8AAIA/AACAvwAAgD8AAIA/AACAvwAAgL8AAIC/AACAPwAAgL8AAIC/AACAPwAAgL8AAIA/AACAvwAAgL8AAIC/AACAPwAAgL8AAIA/AACAvwAAgL8AAIA/AACAvwAAgD8AAIC/AACAvwAAgD8AAIA/AACAPwAAgD8AAIA/AACAvwAAgD8AAIC/AACAPwAAgD8AAIA/AACAPwAAgD8AAIC/AACAvwAAgL8AAIC/AACAvwAAgL8AAIA/AACAvwAAgD8AAIA/AACAvwAAgL8AAIC/AACAvwAAgD8AAIA/AACAvwAAgD8AAIC/AACAPwAAgL8AAIC/AACAPwAAgD8AAIC/AACAPwAAgD8AAIA/AACAPwAAgL8AAIC/AACAPwAAgD8AAIA/AACAPwAAgL8AAIA/AAAAAAAAAAAAAIC/AAAAAAAAAAAAAIC/AAAAAAAAAAAAAIC/AAAAAAAAAAAAAIC/AAAAAAAAAAAAAIC/AAAAAAAAAAAAAIC/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgL8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAACAvwAAAAAAAAAAAACAvwAAAAAAAAAAAACAvwAAAAAAAAAAAACAvwAAAAAAAAAAAACAvwAAAAAAAAAAAACAvwAAAAAAAAAAAACAPwAAAAAAAAAAAACAPwAAAAAAAAAAAACAPwAAAAAAAAAAAACAPwAAAAAAAAAAAACAPwAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAEAAAACAAAAAwAAAAQAAAAFAAAABgAAAAcAAAAIAAAACQAAAAoAAAALAAAADAAAAA0AAAAOAAAADwAAABAAAAARAAAAEgAAABMAAAAUAAAAFQAAABYAAAAXAAAAGAAAABkAAAAaAAAAGwAAABwAAAAdAAAAHgAAAB8AAAAgAAAAIQAAACIAAAAjAAAA"
    }
  ],
  "cameras": [
    {
      "name": "EZEE Camera",
      "perspective": {
        "aspectRatio": 1.3333333730697632,
        "yfov": 0.7853981852531433,
        "zfar": 10000.0,
        "znear": 0.01
      },
      "type": "perspective"
    }
  ],
  "extensions": {
    "KHR_lights_punctual": {
      "lights": [
        {
          "color": [
            1.0,
            1.0,
            1.0
          ],
          "intensity": 250.0,
          "name": "Key",
          "type": "point"
        }
      ]
    }
  },
  "extensionsUsed": [
    "KHR_lights_punctual"
  ],
  "extras": {
    "ezee_coordinate_system": "gltf-y-up",
    "ezee_current_frame": 0.0,
    "ezee_frame_rate": 24.0,
    "ezee_schema_version": 22
  },
  "materials": [
    {
      "alphaMode": "OPAQUE",
      "emissiveFactor": [
        0.4000000059604645,
        0.800000011920929,
        1.0
      ],
      "extras": {
        "ezee_ambient_occlusion": 1.0
      },
      "name": "Ordinary emission",
      "pbrMetallicRoughness": {
        "baseColorFactor": [
          0.10000000149011612,
          0.20000000298023224,
          0.4000000059604645,
          1.0
        ],
        "metallicFactor": 0.20000000298023224,
        "roughnessFactor": 0.4000000059604645
      }
    }
  ],
  "meshes": [
    {
      "name": "Legacy ordinary emitter",
      "primitives": [
        {
          "attributes": {
            "NORMAL": 1,
            "POSITION": 0
          },
          "indices": 2,
          "material": 0,
          "mode": 4
        }
      ]
    }
  ],
  "nodes": [
    {
      "mesh": 0,
      "name": "Legacy ordinary emitter",
      "rotation": [
        0.0,
        -0.0,
        0.0,
        1.0
      ],
      "scale": [
        1.0,
        1.0,
        1.0
      ],
      "translation": [
        0.0,
        0.0,
        0.0
      ]
    },
    {
      "camera": 0,
      "name": "EZEE Camera",
      "rotation": [
        0.47494691610336304,
        0.15220388770103455,
        0.2645132541656494,
        0.8254042863845825
      ],
      "translation": [
        5.0,
        -7.0,
        5.0
      ]
    },
    {
      "extensions": {
        "KHR_lights_punctual": {
          "light": 0
        }
      },
      "name": "Key",
      "translation": [
        4.0,
        -4.0,
        6.0
      ]
    },
    {
      "children": [
        0,
        1,
        2
      ],
      "name": "EZEE Z-up to glTF Y-up",
      "rotation": [
        -0.7071067690849304,
        0.0,
        0.0,
        0.7071067690849304
      ]
    }
  ],
  "scene": 0,
  "scenes": [
    {
      "name": "EZEE Scene",
      "nodes": [
        3
      ]
    }
  ]
}
"####;
