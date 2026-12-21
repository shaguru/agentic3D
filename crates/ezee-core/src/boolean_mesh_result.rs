//! Validated general Boolean meshes and disposable qualification candidates.
//!
//! This is not a scene commit or a publishable-CSG certificate. All component
//! IDs are reserved only in the returned candidate, after checked preflight;
//! source meshes and their allocators are immutable even on success.
//! The `boolean_general_mesh*` entry points consume fresh runtime checks and
//! return editable meshes; the older diagnostic plans retain their separate
//! formal-error and scene-transaction gates.

use crate::{
    boolean_cancellation::checkpoint, general_boolean_output_audit,
    general_boolean_output_audit_with_cancellation, general_boolean_result,
    general_boolean_result_with_cancellation, general_boolean_solid_qualification, ComponentId,
    EzeeError, Face, GeneralBooleanOperand, GeneralBooleanOutputAudit, GeneralBooleanOutputLimits,
    GeneralBooleanResult, GeneralBooleanResultLimits, GeneralBooleanResultOperation,
    GeneralBooleanSolidLimits, GeneralBooleanSolidQualification, Mesh, Result, Vertex,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanMeshCandidateLimits {
    pub result: GeneralBooleanResultLimits,
    pub output: GeneralBooleanOutputLimits,
    pub solids: GeneralBooleanSolidLimits,
    /// Weighted candidate/retained-result allowance, not a process RSS limit.
    pub max_geometry_bytes: usize,
}

impl Default for GeneralBooleanMeshCandidateLimits {
    fn default() -> Self {
        Self {
            result: GeneralBooleanResultLimits::default(),
            output: GeneralBooleanOutputLimits::default(),
            solids: GeneralBooleanSolidLimits::default(),
            max_geometry_bytes: 512 * 1024 * 1024,
        }
    }
}

/// All-new IDs ordered first by canonical vertex, then by result triangle.
/// This is an allocation plan for a disposable candidate, not persisted state.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanMeshAllocation {
    pub first_component_id: u64,
    pub next_component_id: u64,
    pub vertex_ids: Vec<ComponentId>,
    pub face_ids: Vec<ComponentId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanMeshCandidate {
    pub mesh: Mesh,
    pub result: GeneralBooleanResult,
    pub output_audit: GeneralBooleanOutputAudit,
    pub represented_solid: GeneralBooleanSolidQualification,
    pub allocation: GeneralBooleanMeshAllocation,
    pub geometry_bytes: usize,
    pub binary32_candidate_checked: bool,
    /// Full propagated construction/classification certification remains open.
    pub output_geometry_qualified: bool,
    /// The bounded candidate path finished; this does not close G3.
    pub complete: bool,
}

/// Source lineage for a produced triangle face. Corner UVs are already
/// interpolated in the returned Mesh; the operand identifies which material
/// table a scene evaluator must use when it prepares a shared slot table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct BooleanGeneralFaceSource {
    pub operand: GeneralBooleanOperand,
    pub source_face_id: ComponentId,
    pub source_triangle_index: u32,
    pub fragment_index: u32,
    pub reversed: bool,
}

/// A fresh editable CSG mesh checked against the represented input geometry.
/// This is an engineering runtime contract, not a formal certificate enclosing
/// every source/construction rounding error. Unsupported contacts, ambiguous
/// samples, non-manifold results, and work-limit overruns return errors.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct BooleanGeneralMeshResult {
    pub operation: GeneralBooleanResultOperation,
    pub mesh: Mesh,
    pub face_sources: BTreeMap<ComponentId, BooleanGeneralFaceSource>,
    pub occupied_volume: f64,
    pub corner_normals_cleared: bool,
}

/// Compute a validated Boolean mesh, selecting the established exact box
/// kernel when both operands satisfy its existing recognition contract.
///
/// Both immutable operands must already be in one coordinate space. A scene
/// evaluator normally prepares the tool in target-local coordinates before
/// calling this function. All output component IDs are newly allocated from
/// `left.next_component_id`; failure and success consume no source IDs. Source
/// material slots and corner UVs are retained, and corner normals are cleared.
/// Box output preserves the legacy quads and bilinear UV policy byte-for-byte;
/// general output uses triangles and barycentric UVs. The box backend has its
/// fixed bounded work policy and requires default general limits.
pub fn boolean_general_mesh(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
) -> Result<Mesh> {
    runtime_mesh(left, right, operation, limits, None)
}

/// General Boolean evaluation with cooperative cancellation and no partial
/// mesh or allocator publication.
pub fn boolean_general_mesh_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
    token: &AtomicBool,
) -> Result<Mesh> {
    runtime_mesh(left, right, operation, limits, Some(token))
}

fn runtime_mesh(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
    token: Option<&AtomicBool>,
) -> Result<Mesh> {
    checkpoint(token, "runtime.dispatch")?;
    if crate::boolean::is_axis_aligned_box_pair(left, right) {
        // The specialized algorithm visits at most 27 cells. Its independently
        // versioned policy has no general-kernel counters; never silently
        // ignore a caller's custom caps or fall back after a geometry error.
        if limits != GeneralBooleanMeshCandidateLimits::default() {
            return Err(invalid(
                "specialized box dispatch requires default general work limits",
            ));
        }
        let box_operation = match operation {
            GeneralBooleanResultOperation::Union => crate::BooleanBoxOperation::Union,
            GeneralBooleanResultOperation::Intersection => crate::BooleanBoxOperation::Intersection,
            GeneralBooleanResultOperation::Difference => crate::BooleanBoxOperation::Difference,
        };
        let result = crate::boolean_axis_aligned_boxes(left, right, box_operation)?;
        checkpoint(token, "runtime.box.publish")?;
        return Ok(result.mesh);
    }
    Ok(runtime_result(build(left, right, operation, limits, token)?, token)?.mesh)
}

/// Compute the same editable mesh together with per-face material/source
/// lineage. This entry point always uses the triangulated general backend;
/// runtime qualification is rebuilt from the supplied source meshes;
/// caller-authored diagnostic flags never authorize this path.
pub fn boolean_general_mesh_result(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
) -> Result<BooleanGeneralMeshResult> {
    runtime_result(build(left, right, operation, limits, None)?, None)
}

/// Cancellation-aware variant retaining source lineage for scene evaluation.
pub fn boolean_general_mesh_result_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
    token: &AtomicBool,
) -> Result<BooleanGeneralMeshResult> {
    runtime_result(
        build(left, right, operation, limits, Some(token))?,
        Some(token),
    )
}

fn runtime_result(
    candidate: GeneralBooleanMeshCandidate,
    token: Option<&AtomicBool>,
) -> Result<BooleanGeneralMeshResult> {
    checkpoint(token, "runtime.result")?;
    let audit = &candidate.output_audit;
    let solid = &candidate.represented_solid;
    // Consume actual per-result checks, rather than the deliberately false
    // historical flags for ideal-input propagation or scene transactions.
    if !candidate.complete
        || !candidate.binary32_candidate_checked
        || !candidate.result.complete
        || !candidate.result.closed_topology_checked
        || !candidate.result.shell_containment_checked
        || !audit.complete
        || !audit.provenance_checked
        || !audit.f64_finite_checked
        || !audit.f64_topology_checked
        || !audit.f64_embedding_checked
        || !audit.f64_self_intersection_checked
        || !audit.f32_finite_checked
        || !audit.f32_roundtrip_checked
        || !audit.f32_topology_checked
        || !audit.f32_self_intersection_checked
        || !audit.feature_separation_checked
        || !audit.triangle_orientation_interval_checked
        || !solid.complete
        || !solid.shell_containment_checked
        || !solid.source_audit.complete
        || !solid.source_audit.no_self_intersections_found
        || !solid.source_audit.findings.is_empty()
        || !solid.occupied_volume.is_finite()
        || solid.occupied_volume <= 0.0
        || candidate.mesh.faces.is_empty()
        || candidate.mesh.faces.len() != candidate.result.triangles.len()
    {
        return Err(invalid("runtime geometry checks did not complete"));
    }
    let mut face_sources = BTreeMap::new();
    for (face, triangle) in candidate.mesh.faces.iter().zip(&candidate.result.triangles) {
        checkpoint(token, "runtime.provenance")?;
        face_sources.insert(
            face.id,
            BooleanGeneralFaceSource {
                operand: triangle.operand,
                source_face_id: triangle.source_face_id,
                source_triangle_index: triangle.source_triangle_index,
                fragment_index: triangle.fragment_index,
                reversed: triangle.reversed,
            },
        );
    }
    checkpoint(token, "runtime.publish")?;
    Ok(BooleanGeneralMeshResult {
        operation: candidate.result.operation,
        occupied_volume: solid.occupied_volume,
        mesh: candidate.mesh,
        face_sources,
        corner_normals_cleared: true,
    })
}

/// Disposable publication preflight for a future scene transaction.
///
/// This rebuilds the result and represented-output audit, records source and
/// allocator guards, and computes the candidate ID range arithmetically. It
/// deliberately does not allocate component IDs, construct a `Mesh`, mutate
/// either source, or authorize publication while the qualification gates are
/// false.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanMeshPublicationPlan {
    pub operation: GeneralBooleanResultOperation,
    pub left_source_digest: String,
    pub right_source_digest: String,
    pub result_digest: String,
    pub output_audit_digest: String,
    pub source_next_component_id: u64,
    pub planned_next_component_id: u64,
    pub vertex_count: usize,
    pub face_count: usize,
    pub geometry_bytes: usize,
    pub binary32_candidate_checked: bool,
    pub propagated_error_certified: bool,
    pub output_geometry_qualified: bool,
    pub can_publish: bool,
    pub complete: bool,
}

/// Read-only identity and guard record for a future transactional Apply.
///
/// The plan binds every disposable artifact that a scene transaction would
/// consume: both immutable source meshes, the candidate mesh and its result,
/// output audit and rounded-solid evidence, plus the target allocator range
/// and geometry budget.  It deliberately has no mutation method and remains
/// unavailable while the numerical/output qualification gates are false.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct GeneralBooleanMeshApplyPlan {
    pub operation: GeneralBooleanResultOperation,
    pub left_source_digest: String,
    pub right_source_digest: String,
    pub candidate_mesh_digest: String,
    pub result_digest: String,
    pub output_audit_digest: String,
    pub represented_solid_digest: String,
    pub source_next_component_id: u64,
    pub first_component_id: u64,
    pub planned_next_component_id: u64,
    pub vertex_count: usize,
    pub face_count: usize,
    pub geometry_bytes: usize,
    pub max_geometry_bytes: usize,
    pub binary32_candidate_checked: bool,
    pub propagated_error_certified: bool,
    pub output_geometry_qualified: bool,
    pub can_apply: bool,
    pub complete: bool,
}

impl GeneralBooleanMeshApplyPlan {
    /// Bind an already-built disposable candidate without allocating IDs or
    /// mutating either source.  This validates the candidate's internal ID
    /// and count relationships before recording its replay identity.
    pub fn from_candidate(
        left: &Mesh,
        right: &Mesh,
        candidate: &GeneralBooleanMeshCandidate,
        max_geometry_bytes: usize,
    ) -> Result<Self> {
        validate_candidate_for_apply(left, candidate, max_geometry_bytes)?;
        Ok(Self {
            operation: candidate.result.operation,
            left_source_digest: mesh_digest(left)?,
            right_source_digest: mesh_digest(right)?,
            candidate_mesh_digest: mesh_digest(&candidate.mesh)?,
            result_digest: serialized_digest(&candidate.result, "result")?,
            output_audit_digest: serialized_digest(&candidate.output_audit, "output audit")?,
            represented_solid_digest: serialized_digest(
                &candidate.represented_solid,
                "represented solid",
            )?,
            source_next_component_id: left.next_component_id,
            first_component_id: candidate.allocation.first_component_id,
            planned_next_component_id: candidate.allocation.next_component_id,
            vertex_count: candidate.result.vertices.len(),
            face_count: candidate.result.triangles.len(),
            geometry_bytes: candidate.geometry_bytes,
            max_geometry_bytes,
            binary32_candidate_checked: candidate.binary32_candidate_checked,
            propagated_error_certified: false,
            output_geometry_qualified: candidate.output_geometry_qualified,
            can_apply: false,
            complete: candidate.complete,
        })
    }

    /// Revalidate every bound before a future scene transaction clones or
    /// commits the candidate.  Successful guard checks still end in the
    /// diagnostic-only refusal while qualification gates remain closed.
    pub fn validate(
        &self,
        left: &Mesh,
        right: &Mesh,
        candidate: &GeneralBooleanMeshCandidate,
        max_geometry_bytes: usize,
    ) -> Result<()> {
        if mesh_digest(left)? != self.left_source_digest
            || mesh_digest(right)? != self.right_source_digest
        {
            return Err(invalid("Apply plan source mesh digest changed"));
        }
        if left.next_component_id != self.source_next_component_id {
            return Err(invalid("Apply plan source allocator watermark changed"));
        }
        if max_geometry_bytes != self.max_geometry_bytes {
            return Err(invalid("Apply plan geometry budget changed"));
        }
        validate_candidate_for_apply(left, candidate, max_geometry_bytes)?;
        if mesh_digest(&candidate.mesh)? != self.candidate_mesh_digest {
            return Err(invalid("Apply plan candidate mesh digest changed"));
        }
        if serialized_digest(&candidate.result, "result")? != self.result_digest {
            return Err(invalid("Apply plan result digest changed"));
        }
        if serialized_digest(&candidate.output_audit, "output audit")? != self.output_audit_digest {
            return Err(invalid("Apply plan output audit digest changed"));
        }
        if serialized_digest(&candidate.represented_solid, "represented solid")?
            != self.represented_solid_digest
        {
            return Err(invalid("Apply plan represented-solid digest changed"));
        }
        if candidate.result.operation != self.operation
            || candidate.allocation.first_component_id != self.first_component_id
            || candidate.allocation.next_component_id != self.planned_next_component_id
            || candidate.result.vertices.len() != self.vertex_count
            || candidate.result.triangles.len() != self.face_count
            || candidate.geometry_bytes != self.geometry_bytes
        {
            return Err(invalid("Apply plan candidate identity changed"));
        }
        if !self.complete
            || !self.binary32_candidate_checked
            || self.propagated_error_certified
            || self.output_geometry_qualified
            || self.can_apply
        {
            return Err(invalid("Apply plan has invalid qualification state"));
        }
        Err(invalid(
            "transactional Apply is diagnostic-only; qualification is unavailable",
        ))
    }
}

impl GeneralBooleanMeshPublicationPlan {
    /// Recheck source bytes and the source allocator watermark immediately
    /// before a future transaction. The final gate still refuses because this
    /// prototype is diagnostic-only.
    pub fn validate(&self, left: &Mesh, right: &Mesh) -> Result<()> {
        let left_digest = mesh_digest(left)?;
        let right_digest = mesh_digest(right)?;
        if left_digest != self.left_source_digest || right_digest != self.right_source_digest {
            return Err(invalid("publication preflight source mesh changed"));
        }
        if left.next_component_id != self.source_next_component_id {
            return Err(invalid("publication preflight allocator watermark changed"));
        }
        if !self.complete
            || !self.binary32_candidate_checked
            || self.propagated_error_certified
            || self.output_geometry_qualified
            || self.can_publish
        {
            return Err(invalid("publication preflight has invalid gate state"));
        }
        Err(invalid(
            "publication preflight is diagnostic-only; output qualification is unavailable",
        ))
    }
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!(
        "general Boolean mesh candidate: {}",
        message.into()
    ))
}

fn cancelled(token: Option<&AtomicBool>) -> Result<()> {
    checkpoint(token, "candidate")
}

fn mesh_digest(mesh: &Mesh) -> Result<String> {
    serialized_digest(mesh, "source mesh")
}

fn serialized_digest<T: Serialize>(value: &T, label: &str) -> Result<String> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| invalid(format!("{label} digest serialization failed: {error}")))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn validate_candidate_for_apply(
    left: &Mesh,
    candidate: &GeneralBooleanMeshCandidate,
    max_geometry_bytes: usize,
) -> Result<()> {
    if max_geometry_bytes == 0 || candidate.geometry_bytes > max_geometry_bytes {
        return Err(invalid("Apply plan geometry budget is invalid or exceeded"));
    }
    if !candidate.complete
        || !candidate.binary32_candidate_checked
        || candidate.output_geometry_qualified
        || candidate.result.output_geometry_qualified
        || !candidate.result.propagated_error_bound.is_finite()
        || !candidate.result.volume_error_bound.is_finite()
    {
        return Err(invalid("candidate is not in a valid diagnostic state"));
    }
    let vertex_count = candidate.result.vertices.len();
    let face_count = candidate.result.triangles.len();
    if candidate.output_audit.positions_f32.len() != vertex_count
        || candidate.mesh.vertices.len() != vertex_count
        || candidate.mesh.faces.len() != face_count
        || candidate.allocation.vertex_ids.len() != vertex_count
        || candidate.allocation.face_ids.len() != face_count
    {
        return Err(invalid("candidate counts do not match its allocation plan"));
    }
    let component_count = vertex_count
        .checked_add(face_count)
        .ok_or_else(|| invalid("candidate component count overflow"))?;
    if candidate.allocation.first_component_id != left.next_component_id
        || candidate.mesh.next_component_id != candidate.allocation.next_component_id
        || candidate.allocation.next_component_id
            != candidate
                .allocation
                .first_component_id
                .checked_add(
                    u64::try_from(component_count).map_err(|_| {
                        invalid("candidate component count does not fit the allocator")
                    })?,
                )
                .ok_or_else(|| invalid("candidate allocator range overflow"))?
    {
        return Err(invalid("candidate allocator range is inconsistent"));
    }
    for (index, id) in candidate.allocation.vertex_ids.iter().enumerate() {
        if *id != ComponentId(candidate.allocation.first_component_id + index as u64)
            || candidate.mesh.vertices[index].id != *id
        {
            return Err(invalid("candidate vertex ID range is inconsistent"));
        }
    }
    let first_face_id = candidate.allocation.first_component_id + vertex_count as u64;
    for (index, id) in candidate.allocation.face_ids.iter().enumerate() {
        if *id != ComponentId(first_face_id + index as u64) || candidate.mesh.faces[index].id != *id
        {
            return Err(invalid("candidate face ID range is inconsistent"));
        }
    }
    Ok(())
}

fn publication_geometry_bytes(
    result: &GeneralBooleanResult,
    output_audit: &GeneralBooleanOutputAudit,
    vertex_count: usize,
    face_count: usize,
) -> Result<usize> {
    vertex_count
        .checked_mul(1024)
        .and_then(|bytes| {
            face_count
                .checked_mul(2048)
                .and_then(|faces| bytes.checked_add(faces))
        })
        .and_then(|bytes| bytes.checked_add(result.geometry_bytes))
        .and_then(|bytes| bytes.checked_add(output_audit.geometry_bytes))
        .ok_or_else(|| invalid("geometry-byte counter overflow"))
}

/// Rebuild a fresh result and output audit and return a disposable publication
/// plan. No candidate mesh or component ID allocation is performed.
pub fn general_boolean_mesh_publication_plan(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
) -> Result<GeneralBooleanMeshPublicationPlan> {
    if limits.max_geometry_bytes == 0 {
        return Err(invalid("geometry-byte limit must be positive"));
    }
    if limits.output.result != limits.result {
        return Err(invalid("result and output revalidation limits must match"));
    }
    let result = general_boolean_result(left, right, operation, limits.result)?;
    let output_audit = general_boolean_output_audit(left, right, &result, limits.output)?;
    let vertex_count = result.vertices.len();
    let face_count = result.triangles.len();
    if output_audit.positions_f32.len() != vertex_count {
        return Err(invalid("output audit vertex count disagrees with result"));
    }
    let geometry_bytes =
        publication_geometry_bytes(&result, &output_audit, vertex_count, face_count)?;
    if geometry_bytes > limits.max_geometry_bytes {
        return Err(invalid("geometry-byte limit exceeded"));
    }
    let count = vertex_count
        .checked_add(face_count)
        .and_then(|count| u64::try_from(count).ok())
        .ok_or_else(|| invalid("component count overflow"))?;
    let source_next_component_id = left.next_component_id;
    if source_next_component_id == 0 {
        return Err(invalid("component ID allocator must be positive"));
    }
    let planned_next_component_id = source_next_component_id
        .checked_add(count)
        .ok_or_else(|| invalid("component ID space exhausted"))?;
    let result_bytes = serde_json::to_vec(&result)
        .map_err(|error| invalid(format!("result digest serialization failed: {error}")))?;
    let output_bytes = serde_json::to_vec(&output_audit)
        .map_err(|error| invalid(format!("output audit digest serialization failed: {error}")))?;
    Ok(GeneralBooleanMeshPublicationPlan {
        operation,
        left_source_digest: mesh_digest(left)?,
        right_source_digest: mesh_digest(right)?,
        result_digest: blake3::hash(&result_bytes).to_hex().to_string(),
        output_audit_digest: blake3::hash(&output_bytes).to_hex().to_string(),
        source_next_component_id,
        planned_next_component_id,
        vertex_count,
        face_count,
        geometry_bytes,
        binary32_candidate_checked: true,
        propagated_error_certified: false,
        output_geometry_qualified: false,
        can_publish: false,
        complete: true,
    })
}

/// Rebuild the f64 result and output audit from immutable source meshes, then
/// validate an all-new binary32 Mesh without consuming source allocator IDs.
pub fn general_boolean_mesh_candidate(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
) -> Result<GeneralBooleanMeshCandidate> {
    build(left, right, operation, limits, None)
}

/// Build a disposable candidate and bind it to a read-only Apply plan. The
/// returned plan performs no scene mutation and remains unable to authorize a
/// commit while qualification gates are false.
pub fn general_boolean_mesh_apply_plan(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
) -> Result<GeneralBooleanMeshApplyPlan> {
    let candidate = general_boolean_mesh_candidate(left, right, operation, limits)?;
    GeneralBooleanMeshApplyPlan::from_candidate(left, right, &candidate, limits.max_geometry_bytes)
}

/// Cancellation is threaded through reconstruction, output audit, copying,
/// mesh validation, and rounded-solid checks. Allocator and third-party calls
/// remain indivisible; no wall-clock latency guarantee is implied.
pub fn general_boolean_mesh_candidate_with_cancellation(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
    token: &AtomicBool,
) -> Result<GeneralBooleanMeshCandidate> {
    build(left, right, operation, limits, Some(token))
}

fn build(
    left: &Mesh,
    right: &Mesh,
    operation: GeneralBooleanResultOperation,
    limits: GeneralBooleanMeshCandidateLimits,
    token: Option<&AtomicBool>,
) -> Result<GeneralBooleanMeshCandidate> {
    cancelled(token)?;
    if limits.max_geometry_bytes == 0 {
        return Err(invalid("geometry-byte limit must be positive"));
    }
    // Never silently widen a caller's reconstruction work cap. Both phases
    // must use the same policy; a caller changing it sets it in both places.
    if limits.output.result != limits.result {
        return Err(invalid("result and output revalidation limits must match"));
    }
    let result = if let Some(token) = token {
        general_boolean_result_with_cancellation(left, right, operation, limits.result, token)?
    } else {
        general_boolean_result(left, right, operation, limits.result)?
    };
    cancelled(token)?;
    let output_audit = if let Some(token) = token {
        general_boolean_output_audit_with_cancellation(left, right, &result, limits.output, token)?
    } else {
        general_boolean_output_audit(left, right, &result, limits.output)?
    };
    cancelled(token)?;
    if output_audit.positions_f32.len() != result.vertices.len() {
        return Err(invalid("output audit vertex count disagrees with result"));
    }
    let vertex_count = result.vertices.len();
    let face_count = result.triangles.len();
    let geometry_bytes =
        publication_geometry_bytes(&result, &output_audit, vertex_count, face_count)?;
    if geometry_bytes > limits.max_geometry_bytes {
        return Err(invalid("geometry-byte limit exceeded"));
    }
    let count = vertex_count
        .checked_add(face_count)
        .and_then(|count| u64::try_from(count).ok())
        .ok_or_else(|| invalid("component count overflow"))?;
    let first_component_id = left.next_component_id;
    if first_component_id == 0 {
        return Err(invalid("component ID allocator must be positive"));
    }
    // Preflight every ID, including the watermark after the final face. An ID
    // cannot be issued if incrementing the allocator would overflow.
    let next_component_id = first_component_id
        .checked_add(count)
        .ok_or_else(|| invalid("component ID space exhausted"))?;
    let mut mesh = Mesh {
        name: left.name.clone(),
        vertices: Vec::with_capacity(vertex_count),
        faces: Vec::with_capacity(face_count),
        uv0: BTreeMap::new(),
        uv0_seams: BTreeSet::new(),
        uv_sets: BTreeMap::new(),
        corner_normals: BTreeMap::new(),
        next_component_id: first_component_id,
    };
    let mut vertex_ids = Vec::with_capacity(vertex_count);
    let mut face_ids = Vec::with_capacity(face_count);
    for (index, position) in output_audit.positions_f32.iter().enumerate() {
        checkpoint(token, "candidate.copy.vertices")?;
        let id = mesh.allocate()?;
        if id != ComponentId(first_component_id + index as u64) {
            return Err(invalid(
                "candidate allocator order changed during vertex copy",
            ));
        }
        vertex_ids.push(id);
        mesh.vertices.push(Vertex {
            id,
            position: *position,
        });
    }
    let first_face_id = first_component_id + vertex_count as u64;
    for (index, triangle) in result.triangles.iter().enumerate() {
        checkpoint(token, "candidate.copy.faces")?;
        let id = mesh.allocate()?;
        if id != ComponentId(first_face_id + index as u64) {
            return Err(invalid(
                "candidate allocator order changed during face copy",
            ));
        }
        let vertices = triangle
            .vertices
            .iter()
            .map(|index| {
                vertex_ids
                    .get(*index as usize)
                    .copied()
                    .ok_or_else(|| invalid("triangle references missing output vertex"))
            })
            .collect::<Result<Vec<_>>>()?;
        mesh.faces.push(Face {
            id,
            vertices,
            material_slot: triangle.material_slot,
        });
        if let Some(uv) = triangle.uv0 {
            mesh.uv0.insert(id, uv.to_vec());
        }
        face_ids.push(id);
    }
    if mesh.next_component_id != next_component_id {
        return Err(invalid(
            "candidate allocator watermark disagrees with preflight",
        ));
    }
    checkpoint(token, "candidate.validate")?;
    let stats = mesh.validate_with_cancellation(token)?;
    if stats.boundary_edges != 0 {
        return Err(invalid("rounded candidate has boundary edges"));
    }
    cancelled(token)?;
    // Qualify rounded coordinates from scratch. The f64 graph's shell flags
    // cannot establish that topology and geometry survived f32 conversion.
    let represented_solid = if let Some(token) = token {
        crate::general_boolean_solid_qualification_with_cancellation(
            &mesh,
            GeneralBooleanOperand::Left,
            limits.solids,
            token,
        )?
    } else {
        general_boolean_solid_qualification(&mesh, GeneralBooleanOperand::Left, limits.solids)?
    };
    checkpoint(token, "candidate.publish")?;
    Ok(GeneralBooleanMeshCandidate {
        mesh,
        result,
        output_audit,
        represented_solid,
        allocation: GeneralBooleanMeshAllocation {
            first_component_id,
            next_component_id,
            vertex_ids,
            face_ids,
        },
        geometry_bytes,
        binary32_candidate_checked: true,
        output_geometry_qualified: false,
        complete: true,
    })
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use crate::boolean_cancellation::{set_test_cancel_after, set_test_cancel_in_stage};
    use serde_json::json;

    fn tetrahedron(offset: f32) -> Mesh {
        let positions = [
            [offset, offset, offset],
            [offset + 2.0, offset, offset],
            [offset, offset + 2.0, offset],
            [offset, offset, offset + 2.0],
        ];
        let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
        serde_json::from_value(json!({
            "name": "mesh candidate cancellation fixture",
            "vertices": positions.iter().enumerate().map(|(index, position)| {
                json!({"id": index + 1, "position": position})
            }).collect::<Vec<_>>(),
            "faces": faces.iter().enumerate().map(|(index, vertices)| {
                json!({"id": index + 5, "vertices": vertices})
            }).collect::<Vec<_>>(),
            "next_component_id": 9
        }))
        .unwrap()
    }

    #[test]
    fn runtime_provenance_and_publication_cancel_atomically_after_completed_geometry() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        for stage in ["runtime.provenance", "runtime.publish"] {
            let token = AtomicBool::new(false);
            set_test_cancel_in_stage(stage, 0);
            let result = boolean_general_mesh_result_with_cancellation(
                &left,
                &right,
                GeneralBooleanResultOperation::Difference,
                GeneralBooleanMeshCandidateLimits::default(),
                &token,
            );
            set_test_cancel_after(None);
            assert!(result.unwrap_err().to_string().contains(stage));
            assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
        }
    }

    fn assert_cancelled_at(
        left: &Mesh,
        right: &Mesh,
        limits: GeneralBooleanMeshCandidateLimits,
        stage: &'static str,
        checkpoints: usize,
        before: &[u8],
    ) {
        let allocator_watermarks = (left.next_component_id, right.next_component_id);
        let token = AtomicBool::new(false);
        set_test_cancel_in_stage(stage, checkpoints);
        let result = general_boolean_mesh_candidate_with_cancellation(
            left,
            right,
            GeneralBooleanResultOperation::Difference,
            limits,
            &token,
        );
        set_test_cancel_after(None);
        let error = result.expect_err("selected candidate stage must cancel");
        assert!(matches!(error, EzeeError::InvalidArgument(_)), "{error}");
        assert!(error.to_string().contains(stage), "{stage}: {error}");
        assert_eq!(serde_json::to_vec(&(left, right)).unwrap(), before);
        assert_eq!(
            (left.next_component_id, right.next_component_id),
            allocator_watermarks,
        );
    }

    fn assert_upstream_checkpoint_count(
        left: &Mesh,
        right: &Mesh,
        limits: GeneralBooleanMeshCandidateLimits,
        stage: &'static str,
        checkpoints: usize,
    ) {
        let token = AtomicBool::new(false);
        set_test_cancel_in_stage(stage, checkpoints);
        let upstream = (|| -> Result<()> {
            let result = general_boolean_result_with_cancellation(
                left,
                right,
                GeneralBooleanResultOperation::Difference,
                limits.result,
                &token,
            )?;
            general_boolean_output_audit_with_cancellation(
                left,
                right,
                &result,
                limits.output,
                &token,
            )?;
            Ok(())
        })();
        // A successful reconstruction and output revalidation must consume
        // exactly the stated count. One explicit sentinel then cancels. This
        // control fails if upstream validation/qualification call counts change.
        let sentinel = upstream
            .as_ref()
            .ok()
            .map(|()| checkpoint(Some(&token), stage));
        set_test_cancel_after(None);
        upstream.expect("all upstream calls must finish before the selected candidate stage");
        let error = sentinel
            .unwrap()
            .expect_err("upstream checkpoint count must be exact");
        assert!(error.to_string().contains(stage), "{stage}: {error}");
    }

    #[test]
    fn candidate_copy_validate_publish_and_rounded_solid_cancel_without_source_mutation() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let limits = GeneralBooleanMeshCandidateLimits::default();
        for (stage, checkpoints) in [
            ("candidate.copy.vertices", 1),
            ("candidate.copy.faces", 1),
            ("candidate.validate", 0),
            ("candidate.publish", 0),
        ] {
            assert_cancelled_at(&left, &right, limits, stage, checkpoints, &before);
        }

        // Each source qualification visits the four tetrahedron triangles.
        // Reconstruction qualifies both sources; output revalidation repeats
        // reconstruction. Skip those four complete qualifications, then cancel
        // on the second triangle of the rounded candidate's solid check.
        let upstream_shell_edges = 4 * left.faces.len();
        assert_upstream_checkpoint_count(
            &left,
            &right,
            limits,
            "solid.shell.edges",
            upstream_shell_edges,
        );
        assert_cancelled_at(
            &left,
            &right,
            limits,
            "solid.shell.edges",
            upstream_shell_edges + 1,
            &before,
        );

        // One reconstruction validates two extracts for each source solid
        // qualification, then the ordinary source ledger, fragment source
        // ledger, and intersection source ledger: ten source validations.
        // Output revalidation repeats them. Skip all twenty four-face source
        // scans, then cancel on the candidate validator's second face.
        let upstream_validated_faces = 2 * (2 * 2 + 2 + 2 + 2) * left.faces.len();
        assert_upstream_checkpoint_count(
            &left,
            &right,
            limits,
            "mesh.validate.faces",
            upstream_validated_faces,
        );
        assert_cancelled_at(
            &left,
            &right,
            limits,
            "mesh.validate.faces",
            upstream_validated_faces + 1,
            &before,
        );

        let retried = general_boolean_mesh_candidate_with_cancellation(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
            &AtomicBool::new(false),
        )
        .expect("cleared cancellation hook should permit a complete retry");
        assert!(retried.complete && retried.binary32_candidate_checked);
        assert_eq!(
            retried.allocation.first_component_id,
            left.next_component_id
        );
        assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    }

    #[test]
    fn publication_plan_binds_fresh_audits_and_rejects_source_or_allocator_drift() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let plan = general_boolean_mesh_publication_plan(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            GeneralBooleanMeshCandidateLimits::default(),
        )
        .expect("publication plan should build from the disposable fixture");
        assert!(plan.complete && plan.binary32_candidate_checked);
        assert!(!plan.propagated_error_certified);
        assert!(!plan.output_geometry_qualified && !plan.can_publish);
        assert!(plan.vertex_count > 0 && plan.face_count > 0);
        assert!(plan.planned_next_component_id > plan.source_next_component_id);
        let error = plan.validate(&left, &right).unwrap_err();
        assert!(error.to_string().contains("diagnostic-only"));
        assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);

        let mut changed_source = left.clone();
        changed_source.vertices[0].position[0] += 0.125;
        let error = plan.validate(&changed_source, &right).unwrap_err();
        assert!(error.to_string().contains("source mesh changed"));

        let mut changed_allocator = left.clone();
        changed_allocator.next_component_id += 1;
        let mut allocator_plan = plan.clone();
        allocator_plan.left_source_digest = mesh_digest(&changed_allocator).unwrap();
        let error = allocator_plan
            .validate(&changed_allocator, &right)
            .unwrap_err();
        assert!(error.to_string().contains("allocator watermark changed"));
    }
}

#[cfg(test)]
mod apply_plan_tests {
    use super::*;
    use serde_json::json;

    fn tetrahedron(offset: f32) -> Mesh {
        let positions = [
            [offset, offset, offset],
            [offset + 2.0, offset, offset],
            [offset, offset + 2.0, offset],
            [offset, offset, offset + 2.0],
        ];
        let faces = [[1, 3, 2], [1, 2, 4], [1, 4, 3], [2, 3, 4]];
        serde_json::from_value(json!({
            "name": "mesh apply plan fixture",
            "vertices": positions.iter().enumerate().map(|(index, position)| {
                json!({"id": index + 1, "position": position})
            }).collect::<Vec<_>>(),
            "faces": faces.iter().enumerate().map(|(index, vertices)| {
                json!({"id": index + 5, "vertices": vertices})
            }).collect::<Vec<_>>(),
            "next_component_id": 9
        }))
        .unwrap()
    }

    #[test]
    fn apply_plan_binds_candidate_and_stays_read_only() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let before = serde_json::to_vec(&(&left, &right)).unwrap();
        let limits = GeneralBooleanMeshCandidateLimits::default();
        let candidate = general_boolean_mesh_candidate(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
        )
        .unwrap();
        let plan = GeneralBooleanMeshApplyPlan::from_candidate(
            &left,
            &right,
            &candidate,
            limits.max_geometry_bytes,
        )
        .unwrap();
        assert_eq!(plan.operation, GeneralBooleanResultOperation::Difference);
        assert_eq!(plan.first_component_id, left.next_component_id);
        assert_eq!(
            plan.planned_next_component_id,
            candidate.mesh.next_component_id
        );
        assert!(plan.complete && plan.binary32_candidate_checked);
        assert!(!plan.propagated_error_certified);
        assert!(!plan.output_geometry_qualified && !plan.can_apply);
        let error = plan
            .validate(&left, &right, &candidate, limits.max_geometry_bytes)
            .unwrap_err();
        assert!(error.to_string().contains("diagnostic-only"));
        assert_eq!(serde_json::to_vec(&(&left, &right)).unwrap(), before);
    }

    #[test]
    fn apply_plan_rejects_candidate_source_and_budget_drift() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let limits = GeneralBooleanMeshCandidateLimits::default();
        let candidate = general_boolean_mesh_candidate(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
        )
        .unwrap();
        let plan = GeneralBooleanMeshApplyPlan::from_candidate(
            &left,
            &right,
            &candidate,
            limits.max_geometry_bytes,
        )
        .unwrap();

        let mut changed_source = left.clone();
        changed_source.vertices[0].position[0] += 0.125;
        let error = plan
            .validate(
                &changed_source,
                &right,
                &candidate,
                limits.max_geometry_bytes,
            )
            .unwrap_err();
        assert!(error.to_string().contains("source mesh digest changed"));

        let error = plan
            .validate(&left, &right, &candidate, limits.max_geometry_bytes - 1)
            .unwrap_err();
        assert!(error.to_string().contains("geometry budget changed"));

        let mut changed_candidate = candidate.clone();
        changed_candidate.mesh.vertices[0].position[0] += 0.125;
        let error = plan
            .validate(&left, &right, &changed_candidate, limits.max_geometry_bytes)
            .unwrap_err();
        assert!(error.to_string().contains("candidate mesh digest changed"));

        let mut changed_allocator = left.clone();
        changed_allocator.next_component_id += 1;
        let mut allocator_plan = plan.clone();
        allocator_plan.left_source_digest = mesh_digest(&changed_allocator).unwrap();
        let error = allocator_plan
            .validate(
                &changed_allocator,
                &right,
                &candidate,
                limits.max_geometry_bytes,
            )
            .unwrap_err();
        assert!(error
            .to_string()
            .contains("source allocator watermark changed"));
    }

    #[test]
    fn apply_plan_replay_is_deterministic() {
        let left = tetrahedron(0.0);
        let right = tetrahedron(0.25);
        let limits = GeneralBooleanMeshCandidateLimits::default();
        let first = general_boolean_mesh_apply_plan(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
        )
        .unwrap();
        let second = general_boolean_mesh_apply_plan(
            &left,
            &right,
            GeneralBooleanResultOperation::Difference,
            limits,
        )
        .unwrap();
        assert_eq!(first, second);
    }
}
