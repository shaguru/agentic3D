//! Opt-in seeded campaigns. This is bounded property exploration, not coverage-
//! guided fuzzing, sanitizer qualification, or public-alpha acceptance.

use ezee_core::{
    boolean_axis_aligned_boxes, boolean_union_disjoint, general_boolean_ledger,
    general_boolean_source_audit, BooleanBoxOperation, Command, ComponentId, ComponentTargets,
    GeneralBooleanLimits, GeneralBooleanPairClass, GeneralBooleanSourceAuditLimits,
    GeneralBooleanSourceAuditPolicy, Mesh, ObjectId, Scene, Transform, TransformSpace,
};
use glam::DVec3;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

const MAX_CASE_BYTES: usize = 64 * 1024;
const FAMILIES: [&str; 4] = [
    "raw_mesh",
    "command_wire",
    "boolean_pair",
    "command_atomicity",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // SplitMix64: seed zero is valid; arithmetic is specified on every host.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

fn source(seed: u64) -> Mesh {
    let size = 1.0 + ((seed >> 8) % 24) as f32 * 0.125;
    let mut mesh = Mesh::cube("campaign", size).unwrap();
    mesh.project_uv0_box(1.0).unwrap();
    mesh.weighted_normals().unwrap();
    for face in &mut mesh.faces {
        face.material_slot = Some((seed % 4) as u32);
    }
    if seed & 1 != 0 {
        let mut value = serde_json::to_value(&mesh).unwrap();
        let base = 1_000_000_000 + (seed % 1_000_000);
        let remap = |id: u64| base + id * 127;
        for vertex in value["vertices"].as_array_mut().unwrap() {
            vertex["id"] = json!(remap(vertex["id"].as_u64().unwrap()));
        }
        for face in value["faces"].as_array_mut().unwrap() {
            face["id"] = json!(remap(face["id"].as_u64().unwrap()));
            for vertex in face["vertices"].as_array_mut().unwrap() {
                *vertex = json!(remap(vertex.as_u64().unwrap()));
            }
        }
        for field in ["uv0", "corner_normals"] {
            let attrs = value[field].as_object_mut().unwrap();
            *attrs = std::mem::take(attrs)
                .into_iter()
                .map(|(id, attr)| (remap(id.parse().unwrap()).to_string(), attr))
                .collect();
        }
        value["next_component_id"] = json!(base + 100_000);
        value["vertices"].as_array_mut().unwrap().reverse();
        value["faces"].as_array_mut().unwrap().reverse();
        mesh = serde_json::from_value(value).unwrap();
    }
    mesh
}

fn raw_case(seed: u64, variant: usize) -> Value {
    let mut mesh = serde_json::to_value(source(seed)).unwrap();
    match variant {
        0 => {}
        1 => mesh["vertices"][1]["id"] = mesh["vertices"][0]["id"].clone(),
        2 => mesh["faces"][0]["vertices"][0] = json!(u64::MAX),
        3 => mesh["faces"][0]["vertices"] = json!([1, 2]),
        4 => mesh["next_component_id"] = json!(0),
        5 => mesh["vertices"][0]["position"][0] = json!("NaN"),
        6 => mesh["vertices"][0]["position"] = json!([null, 0, 0]),
        7 => mesh["faces"] = json!(false),
        8 => {
            mesh["faces"][0]["vertices"][0] = mesh["faces"][0]["vertices"][1].clone();
        }
        9 => {
            let id = mesh["faces"][0]["id"].as_u64().unwrap().to_string();
            mesh["uv0"][&id] = json!([[0.0, 0.0]]);
        }
        10 => {
            let id = mesh["faces"][0]["id"].as_u64().unwrap().to_string();
            mesh["corner_normals"][&id] = json!([[0.0, 0.0, 0.0]]);
        }
        11 => mesh["vertices"] = json!([]),
        _ => unreachable!(),
    }
    json!({"mesh":mesh,"must_accept":variant == 0,"variant":variant})
}

fn wire_case(seed: u64, variant: usize) -> Value {
    let name = format!("wire-{seed:016x}");
    let size = 0.5 + (seed % 16) as f32 * 0.25;
    let valid = json!({"command":"scene.create_cube","args":{"name":name,"size":size}});
    let encoded = match variant {
        0 => serde_json::to_vec(&valid).unwrap(),
        1 => br#"{"command":"scene.create_cube","command":"scene.create_cube","args":{"name":"x","size":1}}"#.to_vec(),
        2 => br#"{"command":"mesh.boolean_union_disjoint","args":{"target_object_id":1}}"#.to_vec(),
        3 => br#"{"command":"scene.create_cube","args":{"name":"x","size":"NaN"}}"#.to_vec(),
        4 => br#"{"command":"scene.create_cube","args":{"name":"x","size":1,"extra":true}}"#.to_vec(),
        5 => br#"{"command":"scene.unknown","args":{}}"#.to_vec(),
        6 => b"[null,false,0]".to_vec(),
        7 => b"{\"command\":\"\xff\"}".to_vec(),
        8 => vec![b'['].into_iter().cycle().take(256).chain(std::iter::repeat_n(b']', 256)).collect(),
        9 => br#"{"command":"scene.create_cube","args":{"name":"x","size":1e999}}"#.to_vec(),
        _ => unreachable!(),
    };
    json!({"bytes":encoded,"must_accept":variant == 0,"variant":variant})
}

fn pair_case(seed: u64, variant: usize) -> Value {
    let left = source(seed);
    let mut right = source(seed ^ 0xabcdef);
    let left_extent = left
        .vertices
        .iter()
        .map(|v| v.position[0].abs())
        .fold(0.0_f32, f32::max);
    let right_extent = right
        .vertices
        .iter()
        .map(|v| v.position[0].abs())
        .fold(0.0_f32, f32::max);
    let axis = (seed % 3) as usize;
    let distance = match variant {
        0 => left_extent + right_extent + 1.0 + (seed % 8) as f32,
        1 => left_extent + right_extent,
        2 => (left_extent + right_extent) * 0.5,
        3 => 0.0,
        _ => unreachable!(),
    };
    for vertex in &mut right.vertices {
        vertex.position[axis] += distance;
    }
    json!({"left":left,"right":right,"must_accept":variant == 0,"variant":variant})
}

fn atomic_case(seed: u64, variant: usize) -> Value {
    json!({"seed":seed,"variant":variant})
}

fn make_case(family: &str, seed: u64, index: usize) -> Value {
    match family {
        "raw_mesh" => raw_case(seed, index % 12),
        "command_wire" => wire_case(seed, index % 10),
        "boolean_pair" => pair_case(seed, index % 4),
        "command_atomicity" => atomic_case(seed, index % 4),
        _ => panic!("unknown campaign family {family}"),
    }
}

fn raw_outcome(case: &Value) -> Value {
    let result = serde_json::from_value::<Mesh>(case["mesh"].clone())
        .map_err(|e| e.to_string())
        .and_then(|mesh| {
            // Avoid converting a rejected editable mesh into renderable input.
            mesh.validate().map_err(|e| e.to_string())?;
            mesh.validate_renderable().map_err(|e| e.to_string())?;
            Ok(mesh)
        });
    match result {
        Ok(mesh) => {
            assert_eq!(case["must_accept"], true);
            json!({"accepted":true,"mesh":mesh})
        }
        Err(error) => {
            assert_eq!(case["must_accept"], false, "{error}");
            json!({"accepted":false,"error":error.to_string()})
        }
    }
}

fn wire_outcome(case: &Value) -> Value {
    let bytes: Vec<u8> = serde_json::from_value(case["bytes"].clone()).unwrap();
    let result = serde_json::from_slice::<Command>(&bytes);
    match result {
        Ok(command) => {
            assert_eq!(case["must_accept"], true);
            let mut scene = Scene::default();
            scene.execute(command.clone()).unwrap();
            scene
                .objects()
                .values()
                .next()
                .unwrap()
                .mesh
                .validate()
                .unwrap();
            json!({"accepted":true,"command":command,"digest":scene.digest().unwrap()})
        }
        Err(error) => {
            assert_eq!(case["must_accept"], false, "{error}");
            json!({"accepted":false,"error":error.to_string()})
        }
    }
}

fn independent_volume_and_edges(mesh: &Mesh) -> f64 {
    let positions: BTreeMap<_, _> = mesh
        .vertices
        .iter()
        .map(|v| (v.id, DVec3::from_array(v.position.map(f64::from))))
        .collect();
    assert_eq!(positions.len(), mesh.vertices.len());
    let reference = *positions.values().next().unwrap();
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    let mut volume = 0.0;
    for face in &mesh.faces {
        for i in 0..face.vertices.len() {
            let a = face.vertices[i];
            let b = face.vertices[(i + 1) % face.vertices.len()];
            edges.entry((a.min(b), a.max(b))).or_default().push((a, b));
        }
        let p = positions[&face.vertices[0]] - reference;
        for i in 1..face.vertices.len() - 1 {
            volume += p.dot(
                (positions[&face.vertices[i]] - reference)
                    .cross(positions[&face.vertices[i + 1]] - reference),
            ) / 6.0;
        }
    }
    for uses in edges.values() {
        assert_eq!(uses.len(), 2);
        assert_eq!(uses[0], (uses[1].1, uses[1].0));
    }
    assert!(volume.is_finite() && volume > 0.0);
    volume
}

fn pair_outcome(case: &Value) -> Value {
    let left: Mesh = serde_json::from_value(case["left"].clone()).unwrap();
    let right: Mesh = serde_json::from_value(case["right"].clone()).unwrap();
    let before = serde_json::to_vec(&(&left, &right)).unwrap();
    let result = boolean_union_disjoint(&left, &right);
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    let disjoint_result = match result {
        Ok(mesh) => {
            assert_eq!(case["must_accept"], true);
            mesh.validate().unwrap();
            let expected =
                independent_volume_and_edges(&left) + independent_volume_and_edges(&right);
            let volume = independent_volume_and_edges(&mesh);
            assert!((volume - expected).abs() <= expected * 1.0e-6);
            json!({"accepted":true,"mesh":mesh,"volume":volume})
        }
        Err(error) => {
            assert_eq!(case["must_accept"], false, "{error}");
            json!({"accepted":false,"error":error.to_string()})
        }
    };
    let bounds = |mesh: &Mesh| {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for vertex in &mesh.vertices {
            let p = DVec3::from_array(vertex.position.map(f64::from));
            min = min.min(p);
            max = max.max(p);
        }
        (min, max)
    };
    let (left_min, left_max) = bounds(&left);
    let (right_min, right_max) = bounds(&right);
    let left_volume = (left_max - left_min).element_product();
    let right_volume = (right_max - right_min).element_product();
    let overlap = (left_max.min(right_max) - left_min.max(right_min))
        .max(DVec3::ZERO)
        .element_product();
    let mut box_results = Vec::new();
    for (a, b, operation, expected) in [
        (
            &left,
            &right,
            BooleanBoxOperation::Union,
            left_volume + right_volume - overlap,
        ),
        (&left, &right, BooleanBoxOperation::Intersection, overlap),
        (
            &left,
            &right,
            BooleanBoxOperation::Difference,
            left_volume - overlap,
        ),
        (
            &right,
            &left,
            BooleanBoxOperation::Difference,
            right_volume - overlap,
        ),
    ] {
        let result = boolean_axis_aligned_boxes(a, b, operation);
        if case["variant"] == 1 {
            assert!(result
                .unwrap_err()
                .to_string()
                .contains("touching or near-contact"));
            box_results.push(json!({"rejected":"contact"}));
        } else if expected == 0.0 {
            assert!(result.unwrap_err().to_string().contains("empty result"));
            box_results.push(json!({"rejected":"empty"}));
        } else {
            let value = result.unwrap();
            value.mesh.validate().unwrap();
            let volume = independent_volume_and_edges(&value.mesh);
            assert!((volume - expected).abs() <= expected * 1.0e-6);
            assert!(value.corner_normals_cleared && value.mesh.corner_normals.is_empty());
            assert_eq!(value.face_sources.len(), value.mesh.faces.len());
            for face in &value.mesh.faces {
                assert!(value.face_sources.contains_key(&face.id));
                assert_eq!(value.mesh.uv0[&face.id].len(), face.vertices.len());
            }
            box_results.push(serde_json::to_value(value).unwrap());
        }
    }
    let mut general_witnesses = Vec::new();
    let mut rotated = right.clone();
    let angle = 0.17 + (left.vertices[0].id.0 % 32) as f32 * 0.03125;
    let (sine, cosine) = angle.sin_cos();
    for vertex in &mut rotated.vertices {
        let [x, y, z] = vertex.position;
        vertex.position = [x * cosine - y * sine, x * sine + y * cosine, z + 0.125];
    }
    for operand in [&right, &rotated] {
        let source_before = serde_json::to_vec(&(&left, operand)).unwrap();
        let ledger =
            general_boolean_ledger(&left, operand, GeneralBooleanLimits::default()).unwrap();
        assert!(
            !ledger.left.self_intersections_checked && !ledger.right.self_intersections_checked
        );
        assert_eq!(ledger.candidates.len(), ledger.pairs.len());
        assert_eq!(
            ledger.event_count,
            ledger
                .pairs
                .iter()
                .filter(|pair| pair.class != GeneralBooleanPairClass::Disjoint)
                .count()
        );
        let mut source_audits = Vec::new();
        for (source, mesh) in [(&ledger.left, &left), (&ledger.right, operand)] {
            assert_eq!(source.triangles.len(), 12);
            let audit = general_boolean_source_audit(
                mesh,
                source.operand,
                GeneralBooleanSourceAuditLimits::default(),
                GeneralBooleanSourceAuditPolicy::ReportFindings,
            )
            .unwrap();
            // Each source is an analytically convex cube, including the
            // rotated case: its only self-contacts are prescribed topology.
            assert!(audit.complete && audit.no_self_intersections_found);
            assert!(audit.findings.is_empty());
            assert_eq!(audit.unresolved_findings, 0);
            assert_eq!(audit.triangle_count, 12);
            assert_eq!(audit.pair_tests, 12 * 11 / 2);
            assert!(!audit.shell_containment_checked);
            let mut reordered_source = mesh.clone();
            reordered_source.vertices.reverse();
            reordered_source.faces.reverse();
            let reordered_audit = general_boolean_source_audit(
                &reordered_source,
                source.operand,
                GeneralBooleanSourceAuditLimits::default(),
                GeneralBooleanSourceAuditPolicy::ReportFindings,
            )
            .unwrap();
            assert_eq!(audit, reordered_audit);
            source_audits.push(audit);
            let expected_volume = independent_volume_and_edges(mesh);
            assert!((source.signed_volume - expected_volume).abs() <= expected_volume * 1.0e-6);
            for triangle in &source.triangles {
                let face = mesh.face(triangle.source_face_id).unwrap();
                let index = triangle.triangle_index as usize + 1;
                assert_eq!(
                    triangle.corner_ids,
                    [
                        face.vertices[0],
                        face.vertices[index],
                        face.vertices[index + 1]
                    ]
                );
                assert_eq!(triangle.material_slot, face.material_slot);
                assert_eq!(
                    triangle.uv0,
                    Some([
                        mesh.uv0[&face.id][0],
                        mesh.uv0[&face.id][index],
                        mesh.uv0[&face.id][index + 1],
                    ])
                );
            }
        }
        let mut reordered_left = left.clone();
        let mut reordered_right = operand.clone();
        reordered_left.vertices.reverse();
        reordered_left.faces.reverse();
        reordered_right.vertices.reverse();
        reordered_right.faces.reverse();
        let reordered = general_boolean_ledger(
            &reordered_left,
            &reordered_right,
            GeneralBooleanLimits::default(),
        )
        .unwrap();
        assert_eq!(ledger, reordered);
        assert_eq!(
            serde_json::to_vec(&(&left, operand)).unwrap(),
            source_before
        );
        general_witnesses.push(json!({"ledger":ledger,"source_audits":source_audits}));
    }
    assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    json!({"accepted":disjoint_result["accepted"],"disjoint_union":disjoint_result,
        "boxes":box_results,"general_ledger_diagnostics":general_witnesses})
}

fn scene_state(scene: &Scene) -> Value {
    json!({"scene":scene,"digest":scene.digest().unwrap(),"journal":scene.command_log_file().unwrap(),"undo":scene.can_undo(),"redo":scene.can_redo()})
}

fn atomic_outcome(case: &Value) -> Value {
    let mut scene = Scene::default();
    for name in ["left", "right"] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size: 2.0,
            })
            .unwrap();
    }
    // Preserve a real redo branch while the rejected prefix allocates new IDs.
    scene.undo().unwrap();
    let mut control = scene.clone();
    let before = scene_state(&scene);
    let seed = case["seed"].as_u64().unwrap();
    let prefix = Command::CreateCube {
        name: format!("prefix-{seed}"),
        size: 1.0 + (seed % 8) as f32 * 0.25,
    };
    let failure = match case["variant"].as_u64().unwrap() {
        0 => Command::BooleanUnionDisjoint {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(1),
        },
        1 => Command::DeleteVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![ComponentId(u64::MAX)],
        },
        2 => Command::CreateCube {
            name: "invalid".into(),
            size: 0.0,
        },
        3 => Command::TransformComponents {
            object_id: ObjectId(1),
            targets: ComponentTargets {
                vertices: vec![ComponentId(1)],
                ..Default::default()
            },
            transform: Transform {
                translation: [f32::INFINITY, 0.0, 0.0],
                ..Default::default()
            },
            space: TransformSpace::Local,
            pivot: None,
        },
        _ => unreachable!(),
    };
    let error = scene
        .execute_batch(
            scene.project_id,
            scene.revision,
            vec![prefix.clone(), failure],
            false,
        )
        .unwrap_err();
    assert_eq!(scene_state(&scene), before);
    for target in [&mut scene, &mut control] {
        target.execute(prefix.clone()).unwrap();
    }
    assert_eq!(scene_state(&scene), scene_state(&control));
    scene.undo().unwrap();
    control.undo().unwrap();
    assert_eq!(scene_state(&scene), scene_state(&control));
    scene.redo().unwrap();
    control.redo().unwrap();
    assert_eq!(scene_state(&scene), scene_state(&control));
    json!({"accepted":false,"error":error.to_string(),"final_digest":scene.digest().unwrap()})
}

fn outcome(family: &str, case: &Value) -> Value {
    match family {
        "raw_mesh" => raw_outcome(case),
        "command_wire" => wire_outcome(case),
        "boolean_pair" => pair_outcome(case),
        "command_atomicity" => atomic_outcome(case),
        _ => unreachable!(),
    }
}

fn campaign(family: &str, seed: u64, cases: usize) -> Value {
    assert!(FAMILIES.contains(&family));
    assert!((1..=4096).contains(&cases));
    let mut rng = Rng(seed);
    let mut input_hash = blake3::Hasher::new();
    let mut outcome_hash = blake3::Hasher::new();
    let mut rejected = 0;
    let mut failures = Vec::new();
    let mut completed = 0;
    for index in 0..cases {
        let case_seed = rng.next();
        let mut case = Value::Null;
        let result = catch_unwind(AssertUnwindSafe(|| {
            case = make_case(family, case_seed, index);
            let bytes = serde_json::to_vec(&case).unwrap();
            assert!(bytes.len() <= MAX_CASE_BYTES);
            input_hash.update(&(bytes.len() as u64).to_le_bytes());
            input_hash.update(&bytes);
            let first = outcome(family, &case);
            let second = outcome(family, &case);
            assert_eq!(first, second, "same case must yield byte-identical facts");
            first
        }));
        match result {
            Ok(value) => {
                completed += 1;
                rejected += usize::from(value["accepted"] == false);
                let encoded = serde_json::to_vec(&value).unwrap();
                outcome_hash.update(&(encoded.len() as u64).to_le_bytes());
                outcome_hash.update(&encoded);
            }
            Err(payload) => {
                let message = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "non-string panic payload".into());
                failures.push(
                    json!({"case_index":index,"case_seed":case_seed,"input":case,"panic":message}),
                );
                // Stop at the first finding; the exact input is preserved.
                break;
            }
        }
    }
    json!({
        "schema_version":1,"family":family,"seed":seed,"requested_cases":cases,
        "completed_cases":completed,
        "rejected_cases":rejected,"case_byte_limit":MAX_CASE_BYTES,
        "input_blake3":input_hash.finalize().to_hex().to_string(),
        "outcome_blake3":outcome_hash.finalize().to_hex().to_string(),
        "failures":failures,"coverage_guided":false,"sanitizers":false,
        "sustained_fuzzing_verified":false,"public_alpha_gates_complete":false
    })
}

#[test]
fn all_families_replay_deterministically_with_zero_seed_and_sparse_ids() {
    for family in FAMILIES {
        let first = campaign(family, 0, 24);
        assert_eq!(first["failures"], json!([]), "family={family}: {first}");
        assert_eq!(first["completed_cases"], 24);
        assert_eq!(first, campaign(family, 0, 24));
    }
}

#[test]
#[ignore = "opt-in bounded campaign; use tools/run_robustness_campaign.py"]
fn run_seeded_campaign_batch() {
    let family = std::env::var("EZEE_CAMPAIGN_FAMILY").expect("explicit family required");
    let seed: u64 = std::env::var("EZEE_CAMPAIGN_SEED")
        .expect("explicit seed required")
        .parse()
        .unwrap();
    let cases: usize = std::env::var("EZEE_CAMPAIGN_CASES")
        .expect("explicit case bound required")
        .parse()
        .unwrap();
    let report_path = std::env::var("EZEE_CAMPAIGN_REPORT").expect("explicit report path required");
    let report = campaign(&family, seed, cases);
    std::fs::write(report_path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    assert_eq!(report["failures"], json!([]), "campaign finding persisted");
}
