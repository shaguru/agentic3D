//! Deterministic Boolean robustness pre-fuzzing.
//!
//! This file deliberately avoids a third-party property-testing dependency.
//! Seeds, mutations, and shrinkable fixtures are fixed so failures can be
//! promoted directly into ordinary regression tests. It is bounded pre-fuzz
//! evidence, not a sustained fuzzing or sanitizer result.

use ezee_core::{
    boolean_mesh_summary, boolean_preflight, boolean_union_disjoint, Command, ComponentId,
    ComponentTargets, Mesh, ObjectId, Scene, Transform, TransformSpace,
};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn range(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low) as u64) as i32
    }
}

fn cube(name: &str) -> Mesh {
    Mesh::cube(name, 2.0).unwrap()
}

fn translated(mut mesh: Mesh, offset: [f32; 3]) -> Mesh {
    for vertex in &mut mesh.vertices {
        for (coordinate, delta) in vertex.position.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
    mesh
}

fn assert_no_panic<T>(label: &str, operation: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(operation))
        .unwrap_or_else(|_| panic!("Boolean robustness panic: {label}"))
}

fn scene_pair_with_disjoint_operands() -> Scene {
    let mut scene = Scene::default();
    for name in ["left", "right"] {
        scene
            .execute(Command::CreateCube {
                name: name.into(),
                size: 2.0,
            })
            .unwrap();
    }
    scene
        .execute(Command::TransformComponents {
            object_id: ObjectId(2),
            targets: ComponentTargets {
                vertices: (1..=8).map(ComponentId).collect(),
                ..Default::default()
            },
            transform: Transform {
                translation: [4.0, 0.0, 0.0],
                ..Default::default()
            },
            space: TransformSpace::Local,
            pivot: None,
        })
        .unwrap();
    scene
}

#[test]
fn seeded_disjoint_unions_are_deterministic_and_validate_as_closed_components() {
    for seed in 1..=64_u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9));
        let offset = [
            rng.range(3, 20) as f32,
            rng.range(-4, 5) as f32,
            rng.range(-4, 5) as f32,
        ];
        let left = cube("seeded left");
        let right = translated(cube("seeded right"), offset);
        let first =
            assert_no_panic("disjoint union", || boolean_union_disjoint(&left, &right)).unwrap();
        let second = boolean_union_disjoint(&left, &right).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        let stats = first.validate().unwrap();
        assert_eq!(
            (stats.vertices, stats.faces, stats.boundary_edges),
            (16, 12, 0)
        );
        let summary = boolean_mesh_summary(&first).unwrap();
        assert!((summary.volume - 16.0).abs() < 1.0e-8, "seed={seed}");
        assert_eq!(
            boolean_preflight(&left, &right).unwrap().relation,
            ezee_core::BooleanOperandRelation::Disjoint
        );
    }
}

#[test]
fn malformed_mesh_corpus_returns_errors_without_panics_or_partial_union() {
    let left = cube("left");
    let mut right = translated(cube("right"), [4.0, 0.0, 0.0]);
    right.project_uv0_box(1.0).unwrap();
    let original = serde_json::to_value(&right).unwrap();
    let mutations: Vec<(&str, Value)> = vec![
        ("/faces/0/vertices/0", json!(999_999_u64)),
        ("/vertices/0/id", json!(2_u64)),
        ("/next_component_id", json!(1_u64)),
        ("/faces/0/vertices", json!([1_u64, 2_u64])),
        ("/uv0/9", json!([[0.0, 0.0]])),
    ];
    for (pointer, replacement) in mutations {
        let mut value = original.clone();
        *value.pointer_mut(pointer).unwrap() = replacement;
        let malformed: Mesh = serde_json::from_value(value).unwrap();
        let summary = assert_no_panic("malformed summary", || boolean_mesh_summary(&malformed));
        assert!(
            summary.is_err(),
            "mutation {pointer} unexpectedly validated"
        );
        let union = assert_no_panic("malformed union", || {
            boolean_union_disjoint(&left, &malformed)
        });
        assert!(union.is_err(), "mutation {pointer} unexpectedly unioned");
    }
}

#[test]
fn command_wire_mutations_reject_without_constructing_partial_commands() {
    let valid = json!({
        "command": "mesh.boolean_union_disjoint",
        "args": {"target_object_id": 1, "operand_object_id": 2}
    });
    let mutations = [
        json!({"command":"mesh.boolean_union_disjoint","args":{"target_object_id":1}}),
        json!({"command":"mesh.boolean_union_disjoint","args":{"target_object_id":1,"operand_object_id":2,"extra":true}}),
        json!({"command":"mesh.boolean_union_unknown","args":{"target_object_id":1,"operand_object_id":2}}),
        json!({"command":"mesh.boolean_union_disjoint","args":{"target_object_id":"1","operand_object_id":2}}),
    ];
    let parsed: Command = serde_json::from_value(valid).unwrap();
    assert_eq!(parsed.name(), "mesh.boolean_union_disjoint");
    let zero_id: Command = serde_json::from_value(json!({
        "command": "mesh.boolean_union_disjoint",
        "args": {"target_object_id": 0, "operand_object_id": 2}
    }))
    .unwrap();
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "wire".into(),
            size: 2.0,
        })
        .unwrap();
    let before = serde_json::to_vec(&scene).unwrap();
    assert!(scene.execute(zero_id).is_err());
    assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
    for mutation in mutations {
        assert!(serde_json::from_value::<Command>(mutation).is_err());
    }
}

#[test]
fn failed_scene_union_keeps_digest_history_and_serialized_state() {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "left".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "right".into(),
            size: 2.0,
        })
        .unwrap();
    let before = serde_json::to_vec(&scene).unwrap();
    let digest = scene.digest().unwrap();
    let revision = scene.revision;
    let journal = serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap();
    let error = scene
        .execute(Command::BooleanUnionDisjoint {
            target_object_id: ObjectId(1),
            operand_object_id: ObjectId(2),
        })
        .unwrap_err();
    assert!(error.to_string().contains("rejects overlapping"));
    assert_eq!(serde_json::to_vec(&scene).unwrap(), before);
    assert_eq!(scene.digest().unwrap(), digest);
    assert_eq!(scene.revision, revision);
    assert_eq!(
        serde_json::to_vec(&scene.command_log_file().unwrap()).unwrap(),
        journal
    );
    assert!(scene.can_undo()); // Existing create history remains intact.
}

#[test]
fn core_and_json_rpc_union_results_match_on_normalized_fields() {
    let mut core = scene_pair_with_disjoint_operands();
    let command = Command::BooleanUnionDisjoint {
        target_object_id: ObjectId(1),
        operand_object_id: ObjectId(2),
    };
    let direct = core.execute(command.clone()).unwrap();

    let mut rpc_scene = scene_pair_with_disjoint_operands();
    let request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "command.execute",
        "params": {
            "project_id": rpc_scene.project_id,
            "expected_revision": rpc_scene.revision,
            "commands": [serde_json::to_value(command).unwrap()]
        }
    });
    let response = ezee_core::protocol::handle_line(&mut rpc_scene, &request.to_string());
    assert!(response.error.is_none(), "{:?}", response.error);
    let rpc_result = response.result.unwrap();
    assert_eq!(
        rpc_result["results"],
        serde_json::to_value(&direct.results).unwrap()
    );
    assert_eq!(
        rpc_result["changed_ids"],
        serde_json::to_value(&direct.changed_ids).unwrap()
    );
    assert_eq!(rpc_result["digest"], direct.digest);
    assert_eq!(rpc_scene.digest().unwrap(), core.digest().unwrap());
}
