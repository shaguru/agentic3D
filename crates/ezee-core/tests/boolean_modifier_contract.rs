use ezee_core::{
    GeneralBooleanModifierEvaluationPolicy, GeneralBooleanModifierOperation,
    GeneralBooleanModifierRecord, GeneralBooleanModifierSpace, ObjectId,
    GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION,
};
use serde_json::json;

fn record() -> GeneralBooleanModifierRecord {
    GeneralBooleanModifierRecord {
        schema_version: GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION,
        modifier_id: 9,
        name: "Cut details".into(),
        target_object_id: ObjectId(2),
        operand_object_id: ObjectId(7),
        operation: GeneralBooleanModifierOperation::Difference,
        frame: 24.5,
        space: GeneralBooleanModifierSpace::TargetLocal,
        evaluation_policy: GeneralBooleanModifierEvaluationPolicy::DiagnosticOnly,
        enabled: true,
        show_viewport: true,
        show_render: false,
    }
}

#[test]
fn current_record_round_trips_to_canonical_json() {
    let original = record();
    let json = original.to_json().unwrap();
    assert_eq!(
        json["schema_version"],
        GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION
    );
    assert_eq!(json["target_object_id"], 2);
    assert_eq!(json["operand_object_id"], 7);
    assert_eq!(
        GeneralBooleanModifierRecord::from_json(&json).unwrap(),
        original
    );
}

#[test]
fn schema_zero_legacy_aliases_migrate_deterministically() {
    let legacy = json!({
        "id": 4,
        "target": 3,
        "operand": 8,
        "op": "union",
        "frame": 12.0
    });
    let migrated = GeneralBooleanModifierRecord::from_json(&legacy).unwrap();
    assert_eq!(
        migrated.schema_version,
        GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION
    );
    assert_eq!(migrated.modifier_id, 4);
    assert_eq!(migrated.target_object_id, ObjectId(3));
    assert_eq!(migrated.operand_object_id, ObjectId(8));
    assert_eq!(migrated.operation, GeneralBooleanModifierOperation::Union);
    assert_eq!(migrated.space, GeneralBooleanModifierSpace::TargetLocal);
    assert_eq!(
        migrated.evaluation_policy,
        GeneralBooleanModifierEvaluationPolicy::DiagnosticOnly
    );
    assert_eq!(legacy.get("schema_version"), None);
}

#[test]
fn malformed_records_and_future_schema_are_refused() {
    let mut invalid = record();
    invalid.modifier_id = 0;
    assert!(invalid.to_json().is_err());

    let mut same_object = record();
    same_object.operand_object_id = same_object.target_object_id;
    assert!(same_object.validate().is_err());

    let future = json!({
        "schema_version": GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION + 1,
        "modifier_id": 1,
        "name": "future",
        "target_object_id": 1,
        "operand_object_id": 2,
        "operation": "union",
        "frame": 0.0,
        "space": "target_local",
        "evaluation_policy": "diagnostic_only"
    });
    assert!(GeneralBooleanModifierRecord::from_json(&future).is_err());

    let mut nonfinite = record().to_json().unwrap();
    nonfinite["frame"] = json!("NaN");
    assert!(GeneralBooleanModifierRecord::from_json(&nonfinite).is_err());
}

#[test]
fn evaluation_boundary_is_explicitly_diagnostic_only() {
    let status = record().evaluation_status().unwrap();
    assert!(status.diagnostic_only);
    assert!(!status.evaluation_available);
    assert!(!status.publication_available);
    assert!(!status.mutation_available);
    assert!(status
        .unavailable_gates
        .contains(&"output_geometry_qualified".to_owned()));

    let mut world = record();
    world.space = GeneralBooleanModifierSpace::World;
    let status = world.evaluation_status().unwrap();
    assert!(status
        .unavailable_gates
        .contains(&"world_space_dependency_transforms".to_owned()));
}

#[test]
fn unknown_fields_are_rejected_after_migration() {
    let mut value = record().to_json().unwrap();
    value["unexpected"] = json!(true);
    assert!(GeneralBooleanModifierRecord::from_json(&value).is_err());
}
