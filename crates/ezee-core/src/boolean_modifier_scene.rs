//! Scene-aware binding for the persisted generalized Boolean modifier.
//!
//! This module joins a validated [`GeneralBooleanModifierRecord`] to the
//! existing read-only scene preview. It deliberately does not create a scene
//! modifier, allocate IDs, publish geometry, write history, or mutate the
//! preview cache beyond the normal session-only read-only evaluation path.

use crate::{
    EvaluationTarget, GeneralBooleanModifierEvaluationStatus, GeneralBooleanModifierOperation,
    GeneralBooleanModifierRecord, GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanScenePreview, ObjectId, Result, Scene,
};
use schemars::JsonSchema;
use serde::Serialize;

pub const GENERAL_BOOLEAN_SCENE_BINDING_VERSION: u32 = 1;

/// Stable metadata for a persisted modifier bound to one scene evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanSceneModifierBinding {
    pub binding_version: u32,
    pub modifier_id: u64,
    pub target_object_id: ObjectId,
    pub operand_object_id: ObjectId,
    pub operation: GeneralBooleanModifierOperation,
    pub target: EvaluationTarget,
    pub frame: f32,
    pub dependency_edges: Vec<(ObjectId, ObjectId)>,
    pub dependency_key: String,
    pub binding_key: String,
    pub status: GeneralBooleanModifierEvaluationStatus,
}

/// A read-only scene modifier evaluation and its deterministic binding.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanSceneModifierPreview {
    pub binding: GeneralBooleanSceneModifierBinding,
    pub preview: GeneralBooleanScenePreview,
}

fn result_operation(operation: GeneralBooleanModifierOperation) -> GeneralBooleanResultOperation {
    match operation {
        GeneralBooleanModifierOperation::Union => GeneralBooleanResultOperation::Union,
        GeneralBooleanModifierOperation::Intersection => {
            GeneralBooleanResultOperation::Intersection
        }
        GeneralBooleanModifierOperation::Difference => GeneralBooleanResultOperation::Difference,
    }
}

fn binding_key(
    record: &GeneralBooleanModifierRecord,
    target: EvaluationTarget,
    limits: GeneralBooleanResultLimits,
    preview: &GeneralBooleanScenePreview,
) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(&(
        GENERAL_BOOLEAN_SCENE_BINDING_VERSION,
        record,
        target,
        limits,
        &preview.dependency_edges,
        &preview.dependency_key,
    ))?)
    .to_hex()
    .to_string())
}

impl Scene {
    /// Bind and evaluate a persisted Boolean modifier through the existing
    /// diagnostic-only preview boundary.
    ///
    /// World-space records are refused until signed/world transform
    /// qualification exists. Target-local records resolve object references,
    /// validate the dependency graph, and produce a stable cache identity, but
    /// all publication and mutation capabilities remain unavailable.
    pub fn general_boolean_modifier_preview(
        &self,
        record: &GeneralBooleanModifierRecord,
        target: EvaluationTarget,
        limits: GeneralBooleanResultLimits,
    ) -> Result<GeneralBooleanSceneModifierPreview> {
        record.validate()?;
        if record.space != crate::GeneralBooleanModifierSpace::TargetLocal {
            return Err(crate::EzeeError::InvalidArgument(
                "general Boolean scene modifier requires qualified target-local space".into(),
            ));
        }
        let preview = self.general_boolean_preview(
            record.target_object_id,
            record.operand_object_id,
            result_operation(record.operation),
            limits,
            target,
            record.frame,
        )?;
        let status = record.evaluation_status()?;
        let binding = GeneralBooleanSceneModifierBinding {
            binding_version: GENERAL_BOOLEAN_SCENE_BINDING_VERSION,
            modifier_id: record.modifier_id,
            target_object_id: record.target_object_id,
            operand_object_id: record.operand_object_id,
            operation: record.operation,
            target,
            frame: record.frame,
            dependency_edges: preview.dependency_edges.clone(),
            dependency_key: preview.dependency_key.clone(),
            binding_key: binding_key(record, target, limits, &preview)?,
            status,
        };
        Ok(GeneralBooleanSceneModifierPreview { binding, preview })
    }
}
