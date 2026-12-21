//! Read-only bridge between Boolean qualification evidence and a scene Apply
//! preview.
//!
//! The bridge is intentionally a diagnostic boundary. It records which
//! evidence and scene gates are still unavailable, binds the immutable scene
//! guard to the evidence digest, and revalidates that binding before any future
//! Apply operation. It never enables publication or mutates a [`Scene`].

use crate::{
    EzeeError, GeneralBooleanQualificationEvidenceMatrix, GeneralBooleanSceneApplyGuard,
    GeneralBooleanSceneApplyPreview, GeneralBooleanSceneApplyPreviewRequest, Result, Scene,
};
use serde::{Deserialize, Serialize};

pub const BOOLEAN_SCENE_QUALIFICATION_BRIDGE_VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanSceneQualificationBridge {
    pub version: u32,
    pub request: GeneralBooleanSceneApplyPreviewRequest,
    pub matrix_digest: String,
    pub scene_guard: GeneralBooleanSceneApplyGuard,
    pub scene_guard_digest: String,
    pub evidence_complete: bool,
    pub evidence_qualified: bool,
    pub unavailable_gates: Vec<String>,
    pub diagnostic_only: bool,
    pub can_apply: bool,
    pub digest: String,
}

#[derive(Serialize)]
struct BridgeIdentity<'a> {
    version: u32,
    request: &'a GeneralBooleanSceneApplyPreviewRequest,
    matrix_digest: &'a str,
    scene_guard: &'a GeneralBooleanSceneApplyGuard,
    scene_guard_digest: &'a str,
    evidence_complete: bool,
    evidence_qualified: bool,
    unavailable_gates: &'a [String],
    diagnostic_only: bool,
    can_apply: bool,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!(
        "general Boolean scene qualification bridge: {}",
        message.into()
    ))
}

fn digest<T: Serialize>(value: &T) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(value)?)
        .to_hex()
        .to_string())
}

fn scene_guard_digest(guard: &GeneralBooleanSceneApplyGuard) -> Result<String> {
    digest(guard)
}

impl GeneralBooleanSceneQualificationBridge {
    /// Bind qualification evidence to a diagnostic-only Scene Apply preview.
    ///
    /// Incomplete or unqualified evidence is represented as unavailable gate
    /// state so an agent can explain the refusal. The bridge itself still
    /// refuses Apply through [`Self::require_ready`].
    pub fn from_matrix_and_preview(
        matrix: &GeneralBooleanQualificationEvidenceMatrix,
        preview: &GeneralBooleanSceneApplyPreview,
    ) -> Result<Self> {
        if matrix.matrix_contract_is_mutating() {
            return Err(invalid(
                "qualification evidence must keep publication and mutation disabled",
            ));
        }
        if !preview.diagnostic_only || preview.can_apply {
            return Err(invalid(
                "scene Apply preview is not diagnostic-only and unavailable",
            ));
        }
        let mut unavailable_gates = Vec::new();
        if !matrix.all_complete {
            unavailable_gates.push("qualification_evidence_incomplete".to_owned());
        }
        if !matrix.all_qualified {
            unavailable_gates.push("qualification_evidence_unqualified".to_owned());
        }
        unavailable_gates.extend(
            preview
                .plan
                .gates
                .missing()
                .into_iter()
                .map(|gate| format!("apply_gate:{gate}")),
        );
        unavailable_gates.sort();
        unavailable_gates.dedup();
        let scene_guard_digest = scene_guard_digest(&preview.scene_guard)?;
        let mut bridge = Self {
            version: BOOLEAN_SCENE_QUALIFICATION_BRIDGE_VERSION,
            request: preview.request.clone(),
            matrix_digest: matrix.digest.clone(),
            scene_guard: preview.scene_guard.clone(),
            scene_guard_digest,
            evidence_complete: matrix.all_complete,
            evidence_qualified: matrix.all_qualified,
            unavailable_gates,
            diagnostic_only: true,
            can_apply: false,
            digest: String::new(),
        };
        bridge.digest = digest(&BridgeIdentity {
            version: bridge.version,
            request: &bridge.request,
            matrix_digest: &bridge.matrix_digest,
            scene_guard: &bridge.scene_guard,
            scene_guard_digest: &bridge.scene_guard_digest,
            evidence_complete: bridge.evidence_complete,
            evidence_qualified: bridge.evidence_qualified,
            unavailable_gates: &bridge.unavailable_gates,
            diagnostic_only: bridge.diagnostic_only,
            can_apply: bridge.can_apply,
        })?;
        Ok(bridge)
    }

    /// Revalidate both the evidence identity and the captured scene guard.
    pub fn revalidate(
        &self,
        scene: &Scene,
        matrix: &GeneralBooleanQualificationEvidenceMatrix,
    ) -> Result<()> {
        if matrix.digest != self.matrix_digest {
            return Err(invalid("qualification evidence digest changed"));
        }
        let preview = scene.general_boolean_scene_apply_preview(self.request.clone())?;
        if preview.scene_guard != self.scene_guard {
            return Err(invalid("scene Apply guard changed before simulation"));
        }
        if !preview.diagnostic_only || preview.can_apply {
            return Err(invalid(
                "scene Apply preview changed its diagnostic-only state",
            ));
        }
        Ok(())
    }

    /// Refuse any attempt to turn the diagnostic bridge into an Apply action.
    pub fn require_ready(&self) -> Result<()> {
        Err(invalid(format!(
            "Apply remains unavailable: {}",
            self.unavailable_gates.join(", ")
        )))
    }
}

impl GeneralBooleanQualificationEvidenceMatrix {
    fn matrix_contract_is_mutating(&self) -> bool {
        self.publication_ready || self.mutation_ready
    }
}
