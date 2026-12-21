//! Deterministic malformed-input preflight.
//!
//! These cases are deliberately small and fixed-seed. They exercise the public
//! JSON/command boundaries for panic freedom, bounded rejection, and atomic
//! scene failures. This is regression/fuzz-preflight evidence; it is not a
//! sustained fuzzing run or a coverage claim.

use ezee_core::{
    Command, ComponentId, ComponentTargets, Mesh, ObjectId, Scene, Transform, TransformSpace,
};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

const MAX_CASE_BYTES: usize = 512 * 1024;
const FIXED_SEED: u64 = 0x5eed_cafe_0123_4567;

#[derive(Clone, Copy)]
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 7;
        value ^= value >> 9;
        value ^= value << 8;
        self.0 = value;
        value
    }
}

fn no_panic<T>(label: &str, operation: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|payload| {
        panic!("malformed-input preflight panicked in {label}: {payload:?}")
    })
}

fn cube_json() -> Value {
    serde_json::to_value(Mesh::cube("malformed-preflight", 2.0).unwrap()).unwrap()
}

fn mutate_mesh(seed: u64, case: usize) -> Value {
    let mut value = cube_json();
    let mut rng = XorShift64(seed ^ (case as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let variant = if case >= 10_000 { 12 } else { rng.next() % 13 };
    match variant {
        0 => {
            value["vertices"][0]["id"] = json!(0_u64);
        }
        1 => {
            value["vertices"][1]["id"] = value["vertices"][0]["id"].clone();
        }
        2 => {
            value["faces"][0]["vertices"][0] = json!(u64::MAX);
        }
        3 => {
            value["faces"][0]["vertices"] = json!([1_u64, 2_u64]);
        }
        4 => {
            value["faces"][0]["vertices"][0] = value["faces"][0]["vertices"][1].clone();
        }
        5 => {
            value["faces"][0]["id"] = json!(u64::MAX - 1);
            value["next_component_id"] = json!(u64::MAX - 1);
        }
        6 => {
            value["faces"][0]["id"] = json!(u64::MAX - 1);
            value["next_component_id"] = json!(u64::MAX);
        }
        7 => {
            value["vertices"][0]["position"][0] = json!("NaN");
        }
        8 => {
            value["vertices"][0]["position"] = json!([null, 0.0, 0.0]);
        }
        9 => {
            value["uv0"] = json!({"10001": [[0.0, 0.0]]});
        }
        10 => {
            value["unknown_field"] = json!(true);
        }
        11 => {
            value["faces"] = json!("not-an-array");
        }
        12 => {
            // Sparse, reordered IDs are a valid stress shape for the same
            // parser/index path. Keep the geometry valid while moving IDs far
            // apart so accidental dense allocation is visible to the test.
            let base = 10_000_000_000_u64 + rng.next() % 1_000_000;
            let mut remap = Vec::new();
            for (index, vertex) in value["vertices"].as_array().unwrap().iter().enumerate() {
                remap.push((vertex["id"].as_u64().unwrap(), base + index as u64 * 137));
            }
            for vertex in value["vertices"].as_array_mut().unwrap() {
                let old = vertex["id"].as_u64().unwrap();
                vertex["id"] = json!(remap.iter().find(|(id, _)| *id == old).unwrap().1);
            }
            for (index, face) in value["faces"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                for id in face["vertices"].as_array_mut().unwrap() {
                    let old = id.as_u64().unwrap();
                    *id = json!(remap.iter().find(|(source, _)| *source == old).unwrap().1);
                }
                face["id"] = json!(base + 1_000_000 + index as u64 * 137);
            }
            value["next_component_id"] = json!(base + 1_000_000 + 10_000);
        }
        _ => unreachable!(),
    }
    value
}

fn malformed_command_cases() -> Vec<Value> {
    vec![
        json!(null),
        json!("scene.create_cube"),
        json!({}),
        json!({"command":"scene.unknown", "args":{}}),
        json!({"command":"scene.create_cube", "args":null}),
        json!({"command":"scene.create_cube", "args":{"name":"bad", "size":"NaN"}}),
        json!({"command":"scene.create_cube", "args":{"name":"bad", "size":null}}),
        json!({"command":"scene.create_cube", "args":{"name":"bad", "size":0.0, "extra":true}}),
        json!({"command":"mesh.delete_vertices", "args":{"object_id":1, "vertex_ids":[u64::MAX]}}),
        json!({"command":"scene.create_cube", "args":{"name":"bad", "size":1.0}, "extra":true}),
    ]
}

#[test]
fn seeded_malformed_mesh_json_is_bounded_and_panic_free() {
    let mut rejected = 0;
    for case in 0..96 {
        let value = mutate_mesh(FIXED_SEED, case);
        let encoded = no_panic("mesh JSON encoding", || serde_json::to_vec(&value).unwrap());
        assert!(
            encoded.len() <= MAX_CASE_BYTES,
            "case {case} exceeded bound"
        );

        let parsed = no_panic("mesh JSON parse", || serde_json::from_value::<Mesh>(value));
        if let Ok(mesh) = parsed {
            let validation = no_panic("mesh validate", || mesh.validate());
            let renderable = no_panic("mesh renderable validate", || mesh.validate_renderable());
            // Cases that happen to remain parseable must still terminate with
            // a bounded validation result; the near-u64/max allocator fixture
            // is intentionally allowed to remain valid.
            if validation.is_err() || renderable.is_err() {
                rejected += 1;
            }
        } else {
            rejected += 1;
        }
    }
    assert!(
        rejected >= 48,
        "only {rejected}/96 malformed cases rejected"
    );
}

#[test]
fn direct_nonfinite_and_allocator_edges_reject_without_panic() {
    let mut nonfinite = Mesh::cube("nonfinite", 2.0).unwrap();
    for coordinate in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        nonfinite.vertices[0].position[0] = coordinate;
        let validation = no_panic("direct nonfinite mesh", || nonfinite.validate());
        assert!(validation.is_err());
    }

    for next_id in [u64::MAX - 1, u64::MAX] {
        let mut value = cube_json();
        value["faces"][0]["id"] = json!(u64::MAX - 1);
        value["next_component_id"] = json!(next_id);
        let parsed = no_panic("near-u64 allocator parse", || {
            serde_json::from_value::<Mesh>(value)
        });
        let mesh = parsed.unwrap();
        let result = no_panic("near-u64 allocator validation", || mesh.validate());
        if next_id == u64::MAX - 1 {
            assert!(result.is_err());
        } else {
            assert!(result.is_ok());
        }
    }
}

#[test]
fn sparse_ids_are_validated_without_dense_allocation_or_panic() {
    for case in 0..16 {
        let value = mutate_mesh(FIXED_SEED ^ 0xfeed_face, 10_000 + case);
        let mesh = no_panic("sparse mesh parse", || {
            serde_json::from_value::<Mesh>(value)
        })
        .unwrap();
        let validation = no_panic("sparse mesh validation", || mesh.validate());
        assert!(
            validation.is_ok(),
            "sparse case {case} rejected: {validation:?}"
        );
    }
}

#[test]
fn malformed_command_envelopes_are_bounded_and_panic_free() {
    for (index, value) in malformed_command_cases().into_iter().enumerate() {
        let encoded = no_panic("command JSON encoding", || {
            serde_json::to_vec(&value).unwrap()
        });
        assert!(
            encoded.len() <= MAX_CASE_BYTES,
            "command case {index} exceeded bound"
        );
        let parsed = no_panic("command envelope parse", || {
            serde_json::from_value::<Command>(value)
        });
        if let Ok(command) = parsed {
            let mut scene = Scene::default();
            let before = serde_json::to_vec(&scene).unwrap();
            let result = no_panic("parsed malformed command execute", || {
                scene.execute(command)
            });
            if result.is_err() {
                assert_eq!(
                    serde_json::to_vec(&scene).unwrap(),
                    before,
                    "case {index} was not atomic"
                );
            }
        }
    }
}

#[test]
fn invalid_commands_with_duplicate_references_and_nonfinite_values_are_atomic() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "atomic malformed preflight".into(),
            size: 2.0,
        })
        .unwrap();
    let before = serde_json::to_vec(&scene).unwrap();
    let invalid = vec![
        Command::DeleteVertices {
            object_id: ObjectId(1),
            vertex_ids: vec![ComponentId(5), ComponentId(5)],
        },
        Command::SelectFaces {
            object_id: ObjectId(1),
            face_ids: vec![ComponentId(u64::MAX), ComponentId(u64::MAX)],
        },
        Command::TransformComponents {
            object_id: ObjectId(1),
            targets: ComponentTargets {
                vertices: vec![ComponentId(5)],
                ..Default::default()
            },
            transform: Transform {
                translation: [f32::NAN, 0.0, 0.0],
                ..Default::default()
            },
            space: TransformSpace::Local,
            pivot: None,
        },
        Command::CreateCube {
            name: "zero-sized".into(),
            size: 0.0,
        },
    ];
    for (index, command) in invalid.into_iter().enumerate() {
        let result = no_panic("atomic malformed command", || scene.execute(command));
        assert!(result.is_err(), "case {index} unexpectedly succeeded");
        assert_eq!(
            serde_json::to_vec(&scene).unwrap(),
            before,
            "case {index} mutated scene"
        );
    }
    for (index, coordinate) in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY]
        .into_iter()
        .enumerate()
    {
        let result = no_panic("nonfinite transform command", || {
            scene.execute(Command::TransformComponents {
                object_id: ObjectId(1),
                targets: ComponentTargets {
                    vertices: vec![ComponentId(5)],
                    ..Default::default()
                },
                transform: Transform {
                    translation: [coordinate, 0.0, 0.0],
                    ..Default::default()
                },
                space: TransformSpace::Local,
                pivot: None,
            })
        });
        assert!(
            result.is_err(),
            "nonfinite case {index} unexpectedly succeeded"
        );
        assert_eq!(
            serde_json::to_vec(&scene).unwrap(),
            before,
            "nonfinite case {index} mutated scene"
        );
    }
}
