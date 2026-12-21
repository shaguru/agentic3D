//! Persisted, versioned generalized Boolean modifier contract.
//!
//! This module is deliberately a schema and evaluation boundary rather than
//! a scene mutation path. It gives a future modifier a stable serialized
//! shape while the qualified Boolean evaluator, publication, and transaction
//! gates are still incomplete.

use crate::{EzeeError, ObjectId, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Version of the standalone persisted generalized Boolean modifier record.
pub const GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION: u32 = 1;

/// Operation requested by a persisted generalized Boolean modifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanModifierOperation {
    #[default]
    Union,
    Intersection,
    Difference,
}

/// Coordinate space in which the operand relation is interpreted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanModifierSpace {
    /// The currently planned scene evaluator's canonical space.
    #[default]
    TargetLocal,
    /// Persisted for forward compatibility; the current boundary reports it
    /// as unavailable until world-space dependency transforms are qualified.
    World,
}

/// Evaluation intent persisted with a modifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanModifierEvaluationPolicy {
    /// Evaluate only as a disposable diagnostic preview.
    #[default]
    DiagnosticOnly,
    /// Future policy requiring every publication gate to be certified.
    RequireQualifiedOutput,
}

/// A serialized generalized Boolean modifier definition.
///
/// The record intentionally does not contain a mesh, generated IDs, history,
/// or an evaluated result. Object references are stable document references;
/// they are resolved by a future scene-integrated evaluator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanModifierRecord {
    pub schema_version: u32,
    pub modifier_id: u64,
    pub name: String,
    pub target_object_id: ObjectId,
    pub operand_object_id: ObjectId,
    pub operation: GeneralBooleanModifierOperation,
    pub frame: f32,
    pub space: GeneralBooleanModifierSpace,
    pub evaluation_policy: GeneralBooleanModifierEvaluationPolicy,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub show_viewport: bool,
    #[serde(default = "default_true")]
    pub show_render: bool,
}

/// Diagnostic capability status for the persisted modifier boundary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanModifierEvaluationStatus {
    pub schema_version: u32,
    pub diagnostic_only: bool,
    pub evaluation_available: bool,
    pub publication_available: bool,
    pub mutation_available: bool,
    pub unavailable_gates: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

fn move_alias(map: &mut Map<String, Value>, canonical: &str, alias: &str) -> Result<()> {
    let Some(value) = map.remove(alias) else {
        return Ok(());
    };
    if let Some(existing) = map.get(canonical) {
        if existing != &value {
            return Err(invalid(format!(
                "legacy Boolean modifier fields {canonical} and {alias} disagree"
            )));
        }
    } else {
        map.insert(canonical.to_owned(), value);
    }
    Ok(())
}

fn migrate_value(value: &mut Value) -> Result<()> {
    let object = value
        .as_object_mut()
        .ok_or_else(|| invalid("general Boolean modifier must be a JSON object"))?;
    let version = match object.get("schema_version") {
        None => 0,
        Some(value) => value
            .as_u64()
            .ok_or_else(|| invalid("general Boolean modifier schema_version must be an integer"))?
            as u32,
    };
    if version > GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION {
        return Err(invalid(format!(
            "unsupported general Boolean modifier schema {version} (current {GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION})"
        )));
    }
    if version == 0 {
        move_alias(object, "modifier_id", "id")?;
        move_alias(object, "target_object_id", "target")?;
        move_alias(object, "operand_object_id", "operand")?;
        move_alias(object, "operation", "op")?;
        move_alias(object, "evaluation_policy", "policy")?;
        object
            .entry("name")
            .or_insert_with(|| json!("General Boolean"));
        object.entry("frame").or_insert_with(|| json!(0.0));
        object
            .entry("space")
            .or_insert_with(|| json!("target_local"));
        object
            .entry("evaluation_policy")
            .or_insert_with(|| json!("diagnostic_only"));
        object.entry("enabled").or_insert_with(|| json!(true));
        object.entry("show_viewport").or_insert_with(|| json!(true));
        object.entry("show_render").or_insert_with(|| json!(true));
        object.insert(
            "schema_version".to_owned(),
            json!(GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION),
        );
    }
    Ok(())
}

impl GeneralBooleanModifierRecord {
    /// Validate the persisted definition without resolving scene references.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION {
            return Err(invalid(format!(
                "general Boolean modifier schema must be {}, got {}",
                GENERAL_BOOLEAN_MODIFIER_SCHEMA_VERSION, self.schema_version
            )));
        }
        if self.modifier_id == 0 {
            return Err(invalid("general Boolean modifier ID must be positive"));
        }
        if self.target_object_id.0 == 0 || self.operand_object_id.0 == 0 {
            return Err(invalid(
                "general Boolean modifier object references must be positive",
            ));
        }
        if self.target_object_id == self.operand_object_id {
            return Err(invalid(
                "general Boolean modifier target and operand must be distinct",
            ));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 256 {
            return Err(invalid(
                "general Boolean modifier name must contain 1..=256 characters",
            ));
        }
        if !self.frame.is_finite() || !(0.0..=1_000_000.0).contains(&self.frame) {
            return Err(invalid(
                "general Boolean modifier frame must be finite and in [0,1000000]",
            ));
        }
        Ok(())
    }

    /// Decode a current or legacy JSON record, applying only deterministic
    /// schema-0 defaults and aliases. The input value is not modified.
    pub fn from_json(value: &Value) -> Result<Self> {
        let mut migrated = value.clone();
        migrate_value(&mut migrated)?;
        let record: Self = serde_json::from_value(migrated)
            .map_err(|error| invalid(format!("invalid general Boolean modifier: {error}")))?;
        record.validate()?;
        Ok(record)
    }

    /// Serialize a validated record in its canonical current schema.
    pub fn to_json(&self) -> Result<Value> {
        self.validate()?;
        serde_json::to_value(self).map_err(|error| {
            invalid(format!(
                "failed to serialize general Boolean modifier: {error}"
            ))
        })
    }

    /// Return the read-only evaluation capability status.
    ///
    /// This deliberately does not evaluate a mesh or resolve object IDs. It
    /// reports the seam that a scene evaluator must satisfy before a persisted
    /// modifier can publish or mutate geometry.
    pub fn evaluation_status(&self) -> Result<GeneralBooleanModifierEvaluationStatus> {
        self.validate()?;
        let mut unavailable_gates = vec![
            "scene_dependency_graph_qualified".to_owned(),
            "propagated_error_certified".to_owned(),
            "output_geometry_qualified".to_owned(),
            "transactional_apply".to_owned(),
        ];
        if self.space == GeneralBooleanModifierSpace::World {
            unavailable_gates.push("world_space_dependency_transforms".to_owned());
        }
        if self.evaluation_policy == GeneralBooleanModifierEvaluationPolicy::RequireQualifiedOutput
        {
            unavailable_gates.push("qualified_output_policy".to_owned());
        }
        unavailable_gates.sort();
        unavailable_gates.dedup();
        Ok(GeneralBooleanModifierEvaluationStatus {
            schema_version: self.schema_version,
            diagnostic_only: true,
            evaluation_available: false,
            publication_available: false,
            mutation_available: false,
            unavailable_gates,
        })
    }
}
