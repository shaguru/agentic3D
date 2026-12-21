use ezee_core::{
    Command, EvaluationTarget, GeneralBooleanModifierEvaluationPolicy,
    GeneralBooleanModifierOperation, GeneralBooleanModifierRecord, GeneralBooleanModifierSpace,
    GeneralBooleanResultLimits, ObjectId, Scene, GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION,
    GENERAL_BOOLEAN_SCENE_BINDING_VERSION,
};

fn scene_with_two_cubes() -> Scene {
    let mut scene = Scene::default();
    scene
        .execute(Command::CreateCube {
            name: "binding target".into(),
            size: 2.0,
        })
        .unwrap();
    scene
        .execute(Command::CreateCube {
            name: "binding operand".into(),
            size: 1.0,
        })
        .unwrap();
    scene
}

fn record(frame: f32) -> GeneralBooleanModifierRecord {
    GeneralBooleanModifierRecord {
        schema_version: GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION,
        modifier_id: 17,
        name: "Scene Boolean".into(),
        target_object_id: ObjectId(1),
        operand_object_id: ObjectId(2),
        operation: GeneralBooleanModifierOperation::Difference,
        frame,
        space: GeneralBooleanModifierSpace::TargetLocal,
        evaluation_policy: GeneralBooleanModifierEvaluationPolicy::DiagnosticOnly,
        enabled: true,
        show_viewport: true,
        show_render: true,
    }
}

#[test]
fn target_local_binding_is_stable_and_diagnostic_only() {
    let scene = scene_with_two_cubes();
    let before = scene.digest().unwrap();
    let limits = GeneralBooleanResultLimits::default();
    let first = scene
        .general_boolean_modifier_preview(&record(0.0), EvaluationTarget::Viewport, limits)
        .unwrap();
    let second = scene
        .general_boolean_modifier_preview(&record(0.0), EvaluationTarget::Viewport, limits)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(
        first.binding.binding_version,
        GENERAL_BOOLEAN_SCENE_BINDING_VERSION
    );
    assert_eq!(
        first.binding.dependency_edges,
        vec![(ObjectId(1), ObjectId(2))]
    );
    assert!(!first.binding.binding_key.is_empty());
    assert!(!first.binding.dependency_key.is_empty());
    assert!(first.binding.status.diagnostic_only);
    assert!(!first.binding.status.evaluation_available);
    assert!(!first.binding.status.publication_available);
    assert!(!first.binding.status.mutation_available);
    assert_eq!(scene.digest().unwrap(), before);
}

#[test]
fn frame_change_invalidates_binding_identity_without_mutation() {
    let scene = scene_with_two_cubes();
    let zero = scene
        .general_boolean_modifier_preview(
            &record(0.0),
            EvaluationTarget::Viewport,
            GeneralBooleanResultLimits::default(),
        )
        .unwrap();
    let later = scene
        .general_boolean_modifier_preview(
            &record(10.0),
            EvaluationTarget::Viewport,
            GeneralBooleanResultLimits::default(),
        )
        .unwrap();
    assert_ne!(zero.binding.binding_key, later.binding.binding_key);
    assert_ne!(zero.binding.dependency_key, later.binding.dependency_key);
    assert_eq!(
        zero.binding.dependency_edges,
        later.binding.dependency_edges
    );
}

#[test]
fn world_space_missing_and_same_object_records_refuse_deterministically() {
    let scene = scene_with_two_cubes();
    let mut world = record(0.0);
    world.space = GeneralBooleanModifierSpace::World;
    let world_error = scene
        .general_boolean_modifier_preview(
            &world,
            EvaluationTarget::Viewport,
            GeneralBooleanResultLimits::default(),
        )
        .unwrap_err()
        .to_string();
    assert!(world_error.contains("target-local"));

    let mut missing = record(0.0);
    missing.operand_object_id = ObjectId(99);
    let missing_error = scene
        .general_boolean_modifier_preview(
            &missing,
            EvaluationTarget::Viewport,
            GeneralBooleanResultLimits::default(),
        )
        .unwrap_err()
        .to_string();
    assert!(!missing_error.is_empty());

    let mut same = record(0.0);
    same.operand_object_id = same.target_object_id;
    assert!(scene
        .general_boolean_modifier_preview(
            &same,
            EvaluationTarget::Viewport,
            GeneralBooleanResultLimits::default(),
        )
        .is_err());
}
