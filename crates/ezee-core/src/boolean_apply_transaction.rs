//! Guarded, atomic transaction foundation for a future generalized Boolean Apply.
//!
//! This module deliberately stops short of changing a live [`Scene`].  It
//! models the state that an eventual Apply transaction must bind, stages all
//! changes on a disposable value, and only replaces the runtime state after
//! every postcondition has passed.  The default plan is diagnostic-only and
//! cannot mutate anything while the numerical, output, dependency, and Apply
//! qualification gates are closed.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const BOOLEAN_APPLY_TRANSACTION_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AllocatorWatermarks {
    pub next_object_id: u64,
    pub next_component_id: u64,
    pub next_modifier_id: u64,
    pub next_shape_key_id: u64,
}

impl Default for AllocatorWatermarks {
    fn default() -> Self {
        Self {
            next_object_id: 1,
            next_component_id: 1,
            next_modifier_id: 1,
            next_shape_key_id: 1,
        }
    }
}

impl AllocatorWatermarks {
    fn validate(&self) -> Result<(), ApplyTransactionError> {
        if self.next_object_id == 0
            || self.next_component_id == 0
            || self.next_modifier_id == 0
            || self.next_shape_key_id == 0
        {
            return Err(ApplyTransactionError::Invalid(
                "allocator watermarks must be non-zero".into(),
            ));
        }
        Ok(())
    }

    fn advance(&self, allocations: &StagedAllocations) -> Result<Self, ApplyTransactionError> {
        self.validate()?;
        Ok(Self {
            next_object_id: advance_one(self.next_object_id, &allocations.object)?,
            next_component_id: advance_one(self.next_component_id, &allocations.component)?,
            next_modifier_id: advance_one(self.next_modifier_id, &allocations.modifier)?,
            next_shape_key_id: advance_one(self.next_shape_key_id, &allocations.shape_key)?,
        })
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IdRange {
    pub first: u64,
    pub count: u64,
}

impl IdRange {
    pub const fn empty() -> Self {
        Self { first: 0, count: 0 }
    }

    fn validate(&self) -> Result<(), ApplyTransactionError> {
        if self.count == 0 {
            if self.first != 0 {
                return Err(ApplyTransactionError::Invalid(
                    "an empty ID range must have first=0".into(),
                ));
            }
            return Ok(());
        }
        if self.first == 0 {
            return Err(ApplyTransactionError::Invalid(
                "a non-empty ID range must start above zero".into(),
            ));
        }
        self.first
            .checked_add(self.count)
            .ok_or(ApplyTransactionError::AllocatorExhausted)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct StagedAllocations {
    pub object: IdRange,
    pub component: IdRange,
    pub modifier: IdRange,
    pub shape_key: IdRange,
}

impl StagedAllocations {
    fn validate(&self) -> Result<(), ApplyTransactionError> {
        self.object.validate()?;
        self.component.validate()?;
        self.modifier.validate()?;
        self.shape_key.validate()?;
        Ok(())
    }
}

fn advance_one(next: u64, range: &IdRange) -> Result<u64, ApplyTransactionError> {
    range.validate()?;
    if range.count == 0 {
        return Ok(next);
    }
    if range.first != next {
        return Err(ApplyTransactionError::Invalid(
            "staged ID range does not begin at the expected allocator watermark".into(),
        ));
    }
    next.checked_add(range.count)
        .ok_or(ApplyTransactionError::AllocatorExhausted)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyQualificationGates {
    pub propagated_error_certified: bool,
    pub output_geometry_qualified: bool,
    pub scene_dependency_qualified: bool,
    pub transactional_apply_ready: bool,
}

impl ApplyQualificationGates {
    pub fn all_satisfied(&self) -> bool {
        self.propagated_error_certified
            && self.output_geometry_qualified
            && self.scene_dependency_qualified
            && self.transactional_apply_ready
    }

    pub fn missing(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if !self.propagated_error_certified {
            missing.push("propagated_error_certified");
        }
        if !self.output_geometry_qualified {
            missing.push("output_geometry_qualified");
        }
        if !self.scene_dependency_qualified {
            missing.push("scene_dependency_qualified");
        }
        if !self.transactional_apply_ready {
            missing.push("transactional_apply_ready");
        }
        missing
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyGuardSnapshot {
    pub project_id: String,
    pub revision: u64,
    pub content_digest: String,
    pub state_digest: String,
    pub source_mesh_digests: Vec<String>,
    pub allocator_watermarks: AllocatorWatermarks,
    pub history_digest: String,
    pub history_len: u64,
    pub selection_digest: String,
}

impl ApplyGuardSnapshot {
    pub fn canonicalize(mut self) -> Result<Self, ApplyTransactionError> {
        if self.project_id.trim().is_empty() {
            return Err(ApplyTransactionError::Invalid(
                "project_id must not be empty".into(),
            ));
        }
        for (name, value) in [
            ("content_digest", &self.content_digest),
            ("state_digest", &self.state_digest),
            ("history_digest", &self.history_digest),
            ("selection_digest", &self.selection_digest),
        ] {
            if value.trim().is_empty() {
                return Err(ApplyTransactionError::Invalid(format!(
                    "{name} must not be empty"
                )));
            }
        }
        if self
            .source_mesh_digests
            .iter()
            .any(|value| value.trim().is_empty())
        {
            return Err(ApplyTransactionError::Invalid(
                "source mesh digests must not be empty".into(),
            ));
        }
        self.source_mesh_digests.sort();
        self.source_mesh_digests.dedup();
        self.allocator_watermarks.validate()?;
        Ok(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyHistoryEntry {
    pub sequence: u64,
    pub operation: String,
    pub revision_before: u64,
    pub revision_after: u64,
    pub content_digest_before: String,
    pub content_digest_after: String,
    pub state_digest_before: String,
    pub state_digest_after: String,
}

impl ApplyHistoryEntry {
    fn validate(&self) -> Result<(), ApplyTransactionError> {
        if self.operation.trim().is_empty()
            || self.content_digest_before.trim().is_empty()
            || self.content_digest_after.trim().is_empty()
            || self.state_digest_before.trim().is_empty()
            || self.state_digest_after.trim().is_empty()
        {
            return Err(ApplyTransactionError::Invalid(
                "history entry operation and digests must not be empty".into(),
            ));
        }
        if self.revision_before.checked_add(1) != Some(self.revision_after) {
            return Err(ApplyTransactionError::Invalid(
                "history entry must advance exactly one revision".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyStagedChanges {
    pub allocations: StagedAllocations,
    pub after_guard: ApplyGuardSnapshot,
    pub history_entry: ApplyHistoryEntry,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyRuntimeState {
    pub guard: ApplyGuardSnapshot,
    pub history: Vec<ApplyHistoryEntry>,
    pub selection_digest: String,
}

impl ApplyRuntimeState {
    pub fn validate(&self) -> Result<(), ApplyTransactionError> {
        let guard = self.guard.clone().canonicalize()?;
        if guard != self.guard {
            return Err(ApplyTransactionError::StateCorrupt(
                "runtime guard is not canonical".into(),
            ));
        }
        if self.selection_digest != guard.selection_digest {
            return Err(ApplyTransactionError::StateCorrupt(
                "runtime selection digest disagrees with its guard".into(),
            ));
        }
        if self.history.len() as u64 != guard.history_len {
            return Err(ApplyTransactionError::StateCorrupt(
                "runtime history length disagrees with its guard".into(),
            ));
        }
        for (index, entry) in self.history.iter().enumerate() {
            entry.validate()?;
            if entry.sequence != index as u64 {
                return Err(ApplyTransactionError::StateCorrupt(
                    "history sequence is not contiguous".into(),
                ));
            }
        }
        if history_digest(&self.history) != guard.history_digest {
            return Err(ApplyTransactionError::StateCorrupt(
                "runtime history digest disagrees with its guard".into(),
            ));
        }
        if guard_state_digest(&guard) != guard.state_digest {
            return Err(ApplyTransactionError::StateCorrupt(
                "runtime state digest disagrees with its guard".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyTransactionPlan {
    pub version: u32,
    pub expected_guard: ApplyGuardSnapshot,
    pub candidate_digest: String,
    pub output_audit_digest: String,
    pub gates: ApplyQualificationGates,
    pub staged: ApplyStagedChanges,
    /// False for every normal/public plan. Tests and a future gated mutation
    /// layer may set this only after all qualification gates are certified.
    mutation_enabled: bool,
    pub plan_digest: String,
}

#[derive(Serialize)]
struct PlanIdentity<'a> {
    version: u32,
    expected_guard: &'a ApplyGuardSnapshot,
    candidate_digest: &'a str,
    output_audit_digest: &'a str,
    gates: &'a ApplyQualificationGates,
    staged: &'a ApplyStagedChanges,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplySimulation {
    pub version: u32,
    pub plan_digest: String,
    pub would_mutate: bool,
    pub unavailable_gates: Vec<String>,
    pub expected_revision: u64,
    pub predicted_revision: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ApplyReceipt {
    pub version: u32,
    pub plan_digest: String,
    pub revision_before: u64,
    pub revision_after: u64,
    pub content_digest_after: String,
    pub state_digest_after: String,
    pub history_sequence: u64,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ApplyTransactionError {
    #[error("invalid Apply transaction: {0}")]
    Invalid(String),
    #[error("Apply guard mismatch for {field}")]
    GuardMismatch { field: &'static str },
    #[error("Apply qualification gates are closed: {missing:?}")]
    QualificationGateClosed { missing: Vec<&'static str> },
    #[error("transactional Apply mutation is unavailable")]
    MutationUnavailable,
    #[error("Apply transaction allocator exhausted")]
    AllocatorExhausted,
    #[error("Apply transaction state is corrupt: {0}")]
    StateCorrupt(String),
    #[error("Apply transaction postcondition failed: {0}")]
    PostconditionFailed(String),
}

impl ApplyTransactionPlan {
    pub fn new(
        expected_guard: ApplyGuardSnapshot,
        candidate_digest: impl Into<String>,
        output_audit_digest: impl Into<String>,
        gates: ApplyQualificationGates,
        staged: ApplyStagedChanges,
    ) -> Result<Self, ApplyTransactionError> {
        let expected_guard = expected_guard.canonicalize()?;
        let candidate_digest = candidate_digest.into();
        let output_audit_digest = output_audit_digest.into();
        if candidate_digest.trim().is_empty() || output_audit_digest.trim().is_empty() {
            return Err(ApplyTransactionError::Invalid(
                "candidate and output audit digests must not be empty".into(),
            ));
        }
        validate_staged(&expected_guard, &staged)?;
        let plan_digest = digest(&PlanIdentity {
            version: BOOLEAN_APPLY_TRANSACTION_VERSION,
            expected_guard: &expected_guard,
            candidate_digest: &candidate_digest,
            output_audit_digest: &output_audit_digest,
            gates: &gates,
            staged: &staged,
        })?;
        Ok(Self {
            version: BOOLEAN_APPLY_TRANSACTION_VERSION,
            expected_guard,
            candidate_digest,
            output_audit_digest,
            gates,
            staged,
            mutation_enabled: false,
            plan_digest,
        })
    }

    pub fn simulate(
        &self,
        current: &ApplyRuntimeState,
    ) -> Result<ApplySimulation, ApplyTransactionError> {
        current.validate()?;
        ensure_guard_matches(&self.expected_guard, &current.guard)?;
        Ok(ApplySimulation {
            version: self.version,
            plan_digest: self.plan_digest.clone(),
            would_mutate: false,
            unavailable_gates: self
                .gates
                .missing()
                .into_iter()
                .map(str::to_string)
                .collect(),
            expected_revision: self.expected_guard.revision,
            predicted_revision: self.staged.after_guard.revision,
        })
    }

    pub fn commit(
        &self,
        current: &mut ApplyRuntimeState,
    ) -> Result<ApplyReceipt, ApplyTransactionError> {
        current.validate()?;
        ensure_guard_matches(&self.expected_guard, &current.guard)?;
        if !self.gates.all_satisfied() {
            return Err(ApplyTransactionError::QualificationGateClosed {
                missing: self.gates.missing(),
            });
        }
        if !self.mutation_enabled {
            return Err(ApplyTransactionError::MutationUnavailable);
        }

        // All changes are made to a disposable clone. A failed postcondition
        // therefore leaves the caller's state byte/field-identical.
        let mut candidate = current.clone();
        candidate.guard = self.staged.after_guard.clone();
        candidate.selection_digest = candidate.guard.selection_digest.clone();
        candidate.history.push(self.staged.history_entry.clone());
        if let Err(error) = candidate.validate() {
            return Err(ApplyTransactionError::PostconditionFailed(
                error.to_string(),
            ));
        }
        *current = candidate;
        Ok(ApplyReceipt {
            version: self.version,
            plan_digest: self.plan_digest.clone(),
            revision_before: self.expected_guard.revision,
            revision_after: self.staged.after_guard.revision,
            content_digest_after: self.staged.after_guard.content_digest.clone(),
            state_digest_after: self.staged.after_guard.state_digest.clone(),
            history_sequence: self.staged.history_entry.sequence,
        })
    }

    #[cfg(test)]
    fn enable_test_mutation(&mut self) {
        self.mutation_enabled = true;
    }
}

fn validate_staged(
    expected: &ApplyGuardSnapshot,
    staged: &ApplyStagedChanges,
) -> Result<(), ApplyTransactionError> {
    staged.allocations.validate()?;
    staged.after_guard.clone().canonicalize()?;
    staged.history_entry.validate()?;
    if staged.after_guard.project_id != expected.project_id
        || staged.after_guard.revision
            != expected
                .revision
                .checked_add(1)
                .ok_or(ApplyTransactionError::Invalid(
                    "revision space exhausted".into(),
                ))?
        || staged.after_guard.content_digest.trim().is_empty()
        || staged.after_guard.source_mesh_digests != expected.source_mesh_digests
        || staged.after_guard.history_len
            != expected
                .history_len
                .checked_add(1)
                .ok_or(ApplyTransactionError::Invalid(
                    "history length exhausted".into(),
                ))?
        || staged.history_entry.sequence != expected.history_len
        || staged.history_entry.revision_before != expected.revision
        || staged.history_entry.revision_after != staged.after_guard.revision
        || staged.history_entry.content_digest_before != expected.content_digest
        || staged.history_entry.content_digest_after != staged.after_guard.content_digest
        || staged.history_entry.state_digest_before != expected.state_digest
        || staged.history_entry.state_digest_after != staged.after_guard.state_digest
    {
        return Err(ApplyTransactionError::Invalid(
            "staged Apply changes do not bind to the expected guard".into(),
        ));
    }
    let expected_allocators = expected.allocator_watermarks.advance(&staged.allocations)?;
    if staged.after_guard.allocator_watermarks != expected_allocators {
        return Err(ApplyTransactionError::Invalid(
            "staged allocator watermarks do not match their ID ranges".into(),
        ));
    }
    Ok(())
}

fn ensure_guard_matches(
    expected: &ApplyGuardSnapshot,
    actual: &ApplyGuardSnapshot,
) -> Result<(), ApplyTransactionError> {
    for (field, equal) in [
        ("project_id", expected.project_id == actual.project_id),
        ("revision", expected.revision == actual.revision),
        (
            "content_digest",
            expected.content_digest == actual.content_digest,
        ),
        ("state_digest", expected.state_digest == actual.state_digest),
        (
            "source_mesh_digests",
            expected.source_mesh_digests == actual.source_mesh_digests,
        ),
        (
            "allocator_watermarks",
            expected.allocator_watermarks == actual.allocator_watermarks,
        ),
        (
            "history_digest",
            expected.history_digest == actual.history_digest,
        ),
        ("history_len", expected.history_len == actual.history_len),
        (
            "selection_digest",
            expected.selection_digest == actual.selection_digest,
        ),
    ] {
        if !equal {
            return Err(ApplyTransactionError::GuardMismatch { field });
        }
    }
    Ok(())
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

fn history_digest(history: &[ApplyHistoryEntry]) -> String {
    let identities: Vec<_> = history
        .iter()
        .map(|entry| HistoryIdentity {
            sequence: entry.sequence,
            operation: &entry.operation,
            revision_before: entry.revision_before,
            revision_after: entry.revision_after,
            content_digest_before: &entry.content_digest_before,
            content_digest_after: &entry.content_digest_after,
        })
        .collect();
    digest(&identities).expect("history identity is serializable")
}

fn guard_state_digest(guard: &ApplyGuardSnapshot) -> String {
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
    .expect("guard identity is serializable")
}

fn digest<T: Serialize>(value: &T) -> Result<String, ApplyTransactionError> {
    let bytes = serde_json::to_vec(value).map_err(|error| {
        ApplyTransactionError::Invalid(format!("digest serialization: {error}"))
    })?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard(
        revision: u64,
        content_digest: &str,
        selection_digest: &str,
        allocators: AllocatorWatermarks,
    ) -> ApplyGuardSnapshot {
        let mut guard = ApplyGuardSnapshot {
            project_id: "project".into(),
            revision,
            content_digest: content_digest.into(),
            state_digest: "placeholder".into(),
            source_mesh_digests: vec!["mesh-a".into(), "mesh-b".into()],
            allocator_watermarks: allocators,
            history_digest: history_digest(&[]),
            history_len: 0,
            selection_digest: selection_digest.into(),
        };
        guard.state_digest = guard_state_digest(&guard);
        guard
    }

    fn runtime() -> ApplyRuntimeState {
        let guard = guard(
            4,
            "content-before",
            "selection-before",
            AllocatorWatermarks::default(),
        );
        ApplyRuntimeState {
            selection_digest: guard.selection_digest.clone(),
            guard,
            history: Vec::new(),
        }
    }

    fn staged(
        before: &ApplyRuntimeState,
        state_digest_after_override: Option<&str>,
    ) -> ApplyStagedChanges {
        let allocations = StagedAllocations {
            object: IdRange {
                first: before.guard.allocator_watermarks.next_object_id,
                count: 1,
            },
            component: IdRange::empty(),
            modifier: IdRange {
                first: before.guard.allocator_watermarks.next_modifier_id,
                count: 1,
            },
            shape_key: IdRange::empty(),
        };
        let after_allocators = before
            .guard
            .allocator_watermarks
            .advance(&allocations)
            .unwrap();
        let mut after = ApplyGuardSnapshot {
            project_id: before.guard.project_id.clone(),
            revision: before.guard.revision + 1,
            content_digest: "content-after".into(),
            state_digest: "placeholder".into(),
            source_mesh_digests: before.guard.source_mesh_digests.clone(),
            allocator_watermarks: after_allocators,
            history_digest: "placeholder".into(),
            history_len: before.guard.history_len + 1,
            selection_digest: "selection-after".into(),
        };
        let mut entry = ApplyHistoryEntry {
            sequence: before.guard.history_len,
            operation: "general_boolean.apply".into(),
            revision_before: before.guard.revision,
            revision_after: after.revision,
            content_digest_before: before.guard.content_digest.clone(),
            content_digest_after: after.content_digest.clone(),
            state_digest_before: before.guard.state_digest.clone(),
            state_digest_after: "placeholder".into(),
        };
        after.history_digest = history_digest(&[entry.clone()]);
        after.state_digest = guard_state_digest(&after);
        entry.state_digest_after = after.state_digest.clone();
        // State digests are intentionally excluded from history_digest, so the
        // history identity remains stable after this postcondition is filled.
        if let Some(override_digest) = state_digest_after_override {
            after.state_digest = override_digest.into();
        }
        ApplyStagedChanges {
            allocations,
            after_guard: after,
            history_entry: entry,
        }
    }

    fn plan(
        before: &ApplyRuntimeState,
        state_digest_after_override: Option<&str>,
    ) -> ApplyTransactionPlan {
        ApplyTransactionPlan::new(
            before.guard.clone(),
            "candidate",
            "output-audit",
            ApplyQualificationGates::default(),
            staged(before, state_digest_after_override),
        )
        .unwrap()
    }

    #[test]
    fn simulation_is_diagnostic_and_commit_is_gate_closed_without_mutation() {
        let before = runtime();
        let mut current = before.clone();
        let plan = plan(&before, None);
        let simulation = plan.simulate(&current).unwrap();
        assert!(!simulation.would_mutate);
        assert_eq!(simulation.unavailable_gates.len(), 4);
        let error = plan.commit(&mut current).unwrap_err();
        assert!(matches!(
            error,
            ApplyTransactionError::QualificationGateClosed { .. }
        ));
        assert_eq!(current, before);
    }

    #[test]
    fn guard_drift_refuses_before_staging() {
        let before = runtime();
        let mut current = before.clone();
        current.guard.revision += 1;
        current.guard.state_digest = guard_state_digest(&current.guard);
        let error = plan(&before, None).simulate(&current).unwrap_err();
        assert_eq!(
            error,
            ApplyTransactionError::GuardMismatch { field: "revision" }
        );
    }

    #[test]
    fn qualified_commit_updates_revision_history_selection_and_allocators_atomically() {
        let before = runtime();
        let mut current = before.clone();
        let mut plan = plan(&before, None);
        plan.gates = ApplyQualificationGates {
            propagated_error_certified: true,
            output_geometry_qualified: true,
            scene_dependency_qualified: true,
            transactional_apply_ready: true,
        };
        plan.enable_test_mutation();
        let receipt = plan.commit(&mut current).unwrap();
        assert_eq!(receipt.revision_before, 4);
        assert_eq!(receipt.revision_after, 5);
        assert_eq!(current.guard.revision, 5);
        assert_eq!(current.guard.history_len, 1);
        assert_eq!(current.selection_digest, "selection-after");
        assert_eq!(current.guard.allocator_watermarks.next_object_id, 2);
        assert_eq!(current.guard.allocator_watermarks.next_modifier_id, 2);
        current.validate().unwrap();
    }

    #[test]
    fn failed_postcondition_rolls_back_every_staged_field() {
        let before = runtime();
        let mut current = before.clone();
        let mut changes = staged(&before, None);
        changes.after_guard.state_digest = "tampered-state-digest".into();
        changes.history_entry.state_digest_after = "tampered-state-digest".into();
        let mut plan = ApplyTransactionPlan::new(
            before.guard.clone(),
            "candidate",
            "audit",
            ApplyQualificationGates::default(),
            changes,
        )
        .unwrap();
        plan.gates = ApplyQualificationGates {
            propagated_error_certified: true,
            output_geometry_qualified: true,
            scene_dependency_qualified: true,
            transactional_apply_ready: true,
        };
        plan.enable_test_mutation();
        let error = plan.commit(&mut current).unwrap_err();
        assert!(matches!(
            error,
            ApplyTransactionError::PostconditionFailed(_)
        ));
        assert_eq!(current, before);
    }

    #[test]
    fn malformed_allocator_range_is_rejected_before_plan_creation() {
        let before = runtime();
        let mut changes = staged(&before, None);
        changes.allocations.object.first = 99;
        let error = ApplyTransactionPlan::new(
            before.guard.clone(),
            "candidate",
            "audit",
            ApplyQualificationGates::default(),
            changes,
        )
        .unwrap_err();
        assert!(matches!(error, ApplyTransactionError::Invalid(_)));
    }

    #[test]
    fn canonical_guard_and_plan_identity_are_stable() {
        let before = runtime();
        let mut unordered = before.guard.clone();
        unordered.source_mesh_digests.reverse();
        let first = ApplyTransactionPlan::new(
            unordered,
            "candidate",
            "output-audit",
            ApplyQualificationGates::default(),
            staged(&before, None),
        )
        .unwrap();
        let second = plan(&before, None);
        assert_eq!(first.expected_guard, second.expected_guard);
        assert_eq!(first.candidate_digest, second.candidate_digest);
        assert_eq!(first.output_audit_digest, second.output_audit_digest);
        assert_eq!(first.gates, second.gates);
        assert_eq!(first.staged, second.staged);
        assert_eq!(first.plan_digest, second.plan_digest);
        assert_eq!(
            first.expected_guard.source_mesh_digests,
            vec!["mesh-a", "mesh-b"]
        );
    }

    #[test]
    fn serialized_plan_rejects_unknown_fields_and_round_trips() {
        let before = runtime();
        let plan = plan(&before, None);
        let value = serde_json::to_value(&plan).unwrap();
        let decoded: ApplyTransactionPlan = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(decoded, plan);
        let mut unknown = value.as_object().unwrap().clone();
        unknown.insert("unexpected".into(), serde_json::json!(true));
        assert!(serde_json::from_value::<ApplyTransactionPlan>(unknown.into()).is_err());
    }
}
