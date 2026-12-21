//! Read-only binding between a [`Scene`] snapshot and the guarded Boolean
//! Apply transaction foundation.
//!
//! This module deliberately stops at transaction preview. It captures the
//! scene's revision, document/state digests, source meshes, allocator
//! watermarks, selection digest, and a monotonic history boundary. It then
//! builds an [`ApplyTransactionPlan`] whose simulation is diagnostic-only;
//! no scene field, ID allocator, selection, history entry, or mesh is changed.

use crate::scene::GeneralBooleanModifierRequest;
use crate::{
    AllocatorWatermarks, ApplyGuardSnapshot, ApplyHistoryEntry, ApplyQualificationGates,
    ApplyRuntimeState, ApplySimulation, ApplyStagedChanges, ApplyTransactionPlan, EvaluationTarget,
    EzeeError, GeneralBooleanResultLimits, GeneralBooleanResultOperation, IdRange, ObjectId,
    Result, Scene, StagedAllocations,
};
use serde::{Deserialize, Serialize};

pub const BOOLEAN_SCENE_APPLY_PREVIEW_VERSION: u32 = 1;

/// The request used to bind one scene snapshot to a future Boolean Apply.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanSceneApplyPreviewRequest {
    pub target_object_id: ObjectId,
    pub operand_object_id: ObjectId,
    pub operation: GeneralBooleanResultOperation,
    pub limits: GeneralBooleanResultLimits,
    pub target: EvaluationTarget,
    pub frame: f32,
    pub candidate_digest: String,
    pub output_audit_digest: String,
}

/// Scene-level guards kept beside the transaction plan for deterministic
/// revalidation. The history value is a monotonic boundary token because the
/// current public Scene API does not expose its private undo journal.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanSceneApplyGuard {
    pub revision: u64,
    pub content_digest: String,
    pub state_digest: String,
    pub source_mesh_digests: Vec<(ObjectId, String)>,
    pub allocator_watermarks: Vec<(ObjectId, u64, u64, u64)>,
    pub history_boundary_digest: String,
    pub history_boundary_revision: u64,
    pub selection_digest: String,
}

/// A diagnostic-only transaction preview bound to one Scene snapshot.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanSceneApplyPreview {
    pub version: u32,
    pub request: GeneralBooleanSceneApplyPreviewRequest,
    pub scene_guard: GeneralBooleanSceneApplyGuard,
    pub runtime: ApplyRuntimeState,
    pub plan: ApplyTransactionPlan,
    pub diagnostic_only: bool,
    pub can_apply: bool,
}

#[derive(Serialize)]
struct HistoryIdentity<'a> {
    sequence: u64,
    operation: &'a str,
    revision_before: u64,
    revision_after: u64,
    content_digest_before: &'a str,
    content_digest_after: &'a str,
}

#[derive(Serialize)]
struct GuardIdentity<'a> {
    project_id: &'a str,
    revision: u64,
    content_digest: &'a str,
    source_mesh_digests: &'a [String],
    allocator_watermarks: &'a AllocatorWatermarks,
    history_digest: &'a str,
    history_len: u64,
    selection_digest: &'a str,
}

fn digest<T: Serialize>(value: &T) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(value)?)
        .to_hex()
        .to_string())
}

fn history_digest(history: &[ApplyHistoryEntry]) -> Result<String> {
    let identities = history
        .iter()
        .map(|entry| HistoryIdentity {
            sequence: entry.sequence,
            operation: &entry.operation,
            revision_before: entry.revision_before,
            revision_after: entry.revision_after,
            content_digest_before: &entry.content_digest_before,
            content_digest_after: &entry.content_digest_after,
        })
        .collect::<Vec<_>>();
    digest(&identities)
}

fn state_digest(guard: &ApplyGuardSnapshot) -> Result<String> {
    digest(&GuardIdentity {
        project_id: &guard.project_id,
        revision: guard.revision,
        content_digest: &guard.content_digest,
        source_mesh_digests: &guard.source_mesh_digests,
        allocator_watermarks: &guard.allocator_watermarks,
        history_digest: &guard.history_digest,
        history_len: guard.history_len,
        selection_digest: &guard.selection_digest,
    })
}

fn collapsed_allocators(values: &[(ObjectId, u64, u64, u64)]) -> AllocatorWatermarks {
    let next_object_id = values
        .iter()
        .map(|(id, _, _, _)| id.0.saturating_add(1))
        .max()
        .unwrap_or(1)
        .max(1);
    let next_component_id = values
        .iter()
        .map(|(_, value, _, _)| *value)
        .max()
        .unwrap_or(1)
        .max(1);
    let next_modifier_id = values
        .iter()
        .map(|(_, _, value, _)| *value)
        .max()
        .unwrap_or(1)
        .max(1);
    let next_shape_key_id = values
        .iter()
        .map(|(_, _, _, value)| *value)
        .max()
        .unwrap_or(1)
        .max(1);
    AllocatorWatermarks {
        next_object_id,
        next_component_id,
        next_modifier_id,
        next_shape_key_id,
    }
}

fn source_tokens(values: &[(ObjectId, String)]) -> Vec<String> {
    values
        .iter()
        .map(|(id, digest)| format!("{}:{digest}", id.0))
        .collect()
}

fn capture_guard(
    scene: &Scene,
    request: &GeneralBooleanSceneApplyPreviewRequest,
) -> Result<(
    GeneralBooleanSceneApplyGuard,
    ApplyRuntimeState,
    ApplyGuardSnapshot,
)> {
    let preflight = scene.general_boolean_apply_preflight(GeneralBooleanModifierRequest {
        target_object_id: request.target_object_id,
        operand_object_id: request.operand_object_id,
        operation: request.operation,
        limits: request.limits,
        target: request.target,
        frame: request.frame,
    })?;
    let selection_digest = digest(scene.selection())?;
    let history_boundary_digest = digest(&(
        BOOLEAN_SCENE_APPLY_PREVIEW_VERSION,
        scene.revision,
        &preflight.content_digest,
        &preflight.state_digest,
    ))?;
    let scene_guard = GeneralBooleanSceneApplyGuard {
        revision: scene.revision,
        content_digest: preflight.content_digest.clone(),
        state_digest: preflight.state_digest.clone(),
        source_mesh_digests: preflight.source_digests.clone(),
        allocator_watermarks: preflight.allocator_watermarks.clone(),
        history_boundary_digest,
        history_boundary_revision: scene.revision,
        selection_digest: selection_digest.clone(),
    };
    let source_mesh_digests = source_tokens(&preflight.source_digests);
    let mut guard = ApplyGuardSnapshot {
        project_id: scene.project_id.to_string(),
        revision: scene.revision,
        content_digest: preflight.content_digest,
        state_digest: String::new(),
        source_mesh_digests,
        allocator_watermarks: collapsed_allocators(&preflight.allocator_watermarks),
        history_digest: digest(&Vec::<HistoryIdentity<'_>>::new())?,
        history_len: 0,
        selection_digest,
    };
    guard.state_digest = state_digest(&guard)?;
    let runtime = ApplyRuntimeState {
        selection_digest: guard.selection_digest.clone(),
        guard: guard.clone(),
        history: Vec::new(),
    };
    runtime
        .validate()
        .map_err(|error| EzeeError::InvalidArgument(error.to_string()))?;
    Ok((scene_guard, runtime, guard))
}

fn build_plan(
    runtime_guard: &ApplyGuardSnapshot,
    request: &GeneralBooleanSceneApplyPreviewRequest,
) -> Result<ApplyTransactionPlan> {
    let revision_after = runtime_guard
        .revision
        .checked_add(1)
        .ok_or_else(|| EzeeError::InvalidArgument("scene revision space exhausted".into()))?;
    let allocations = StagedAllocations {
        object: IdRange::empty(),
        component: IdRange::empty(),
        modifier: IdRange::empty(),
        shape_key: IdRange::empty(),
    };
    let mut after_guard = runtime_guard.clone();
    after_guard.revision = revision_after;
    after_guard.content_digest = request.candidate_digest.clone();
    after_guard.history_len = 1;
    after_guard.history_digest = String::new();
    let mut history_entry = ApplyHistoryEntry {
        sequence: 0,
        operation: "general_boolean.apply.preview".into(),
        revision_before: runtime_guard.revision,
        revision_after,
        content_digest_before: runtime_guard.content_digest.clone(),
        content_digest_after: request.candidate_digest.clone(),
        state_digest_before: runtime_guard.state_digest.clone(),
        state_digest_after: String::new(),
    };
    after_guard.history_digest = history_digest(&[history_entry.clone()])?;
    after_guard.state_digest = state_digest(&after_guard)?;
    history_entry.state_digest_after = after_guard.state_digest.clone();
    ApplyTransactionPlan::new(
        runtime_guard.clone(),
        request.candidate_digest.clone(),
        request.output_audit_digest.clone(),
        ApplyQualificationGates::default(),
        ApplyStagedChanges {
            allocations,
            after_guard,
            history_entry,
        },
    )
    .map_err(|error| EzeeError::InvalidArgument(error.to_string()))
}

impl Scene {
    /// Capture a scene-bound, diagnostic-only Apply plan. The method performs
    /// no live mutation and leaves all IDs, history, selection, and caches
    /// outside the serialized scene boundary.
    pub fn general_boolean_scene_apply_preview(
        &self,
        request: GeneralBooleanSceneApplyPreviewRequest,
    ) -> Result<GeneralBooleanSceneApplyPreview> {
        if request.candidate_digest.trim().is_empty()
            || request.output_audit_digest.trim().is_empty()
        {
            return Err(EzeeError::InvalidArgument(
                "scene Apply preview digests must not be empty".into(),
            ));
        }
        let (scene_guard, runtime, runtime_guard) = capture_guard(self, &request)?;
        let plan = build_plan(&runtime_guard, &request)?;
        Ok(GeneralBooleanSceneApplyPreview {
            version: BOOLEAN_SCENE_APPLY_PREVIEW_VERSION,
            request,
            scene_guard,
            runtime,
            plan,
            diagnostic_only: true,
            can_apply: false,
        })
    }
}

impl GeneralBooleanSceneApplyPreview {
    /// Re-capture the Scene guards and run the existing diagnostic simulation.
    /// Any revision/content/source/allocator/history-boundary/selection drift
    /// is rejected before the transaction plan is consulted.
    pub fn revalidate(&self, scene: &Scene) -> Result<ApplySimulation> {
        let (current, _, _) = capture_guard(scene, &self.request)?;
        if current != self.scene_guard {
            return Err(EzeeError::InvalidArgument(
                "scene Apply preview guard changed before simulation".into(),
            ));
        }
        self.plan
            .simulate(&self.runtime)
            .map_err(|error| EzeeError::InvalidArgument(error.to_string()))
    }
}
