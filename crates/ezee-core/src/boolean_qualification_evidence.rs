//! Detailed, deterministic evidence for the generalized Boolean gates.
//!
//! [`crate::GeneralBooleanQualificationReport`] intentionally keeps the
//! publication decision small.  This module records the checks behind the
//! predicate, construction, contact, and represented-output gates so an
//! agent or UI can explain which boundary is still open.  It remains a
//! diagnostic artifact: `publication_ready` and `mutation_ready` are always
//! false until the independent numerical and scene lifecycle work is closed.

use crate::{
    GeneralBooleanPairClass, GeneralBooleanQualificationEvidence,
    GeneralBooleanQualificationReport, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const GENERAL_BOOLEAN_QUALIFICATION_EVIDENCE_VERSION: u32 = 1;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanQualificationEvidenceDomain {
    Predicate,
    Construction,
    Contact,
    Output,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanQualificationDomainEvidence {
    pub domain: GeneralBooleanQualificationEvidenceDomain,
    /// All bounded checks for this domain completed without malformed input.
    pub complete: bool,
    /// The domain's stronger qualification gate. A diagnostic domain can be
    /// complete while this remains false because a proof boundary is open.
    pub qualified: bool,
    pub checks: usize,
    pub failures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanQualificationEvidenceMatrix {
    pub version: u32,
    pub predicate: GeneralBooleanQualificationDomainEvidence,
    pub construction: GeneralBooleanQualificationDomainEvidence,
    pub contact: GeneralBooleanQualificationDomainEvidence,
    pub output: GeneralBooleanQualificationDomainEvidence,
    pub all_complete: bool,
    pub all_qualified: bool,
    /// Deliberately remains false while publication and scene mutation are
    /// disabled by the current Boolean contract.
    pub publication_ready: bool,
    pub mutation_ready: bool,
    pub digest: String,
}

#[derive(Serialize)]
struct MatrixIdentity<'a> {
    version: u32,
    predicate: &'a GeneralBooleanQualificationDomainEvidence,
    construction: &'a GeneralBooleanQualificationDomainEvidence,
    contact: &'a GeneralBooleanQualificationDomainEvidence,
    output: &'a GeneralBooleanQualificationDomainEvidence,
    all_complete: bool,
    all_qualified: bool,
    publication_ready: bool,
    mutation_ready: bool,
}

fn invalid(message: impl Into<String>) -> crate::EzeeError {
    crate::EzeeError::InvalidArgument(format!(
        "general Boolean qualification evidence: {}",
        message.into()
    ))
}

fn digest<T: Serialize>(value: &T) -> Result<String> {
    let bytes = serde_json::to_vec(value).map_err(|error| invalid(error.to_string()))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn finite_bounds(bounds: crate::GeneralBooleanAabb) -> bool {
    bounds.min.into_iter().chain(bounds.max).all(f64::is_finite)
        && bounds
            .min
            .into_iter()
            .zip(bounds.max)
            .all(|(min, max)| min <= max)
}

fn finite_point(point: [f64; 3]) -> bool {
    point.into_iter().all(f64::is_finite)
}

fn push_failure(failures: &mut Vec<String>, reason: impl Into<String>) {
    failures.push(reason.into());
}

fn finish(
    domain: GeneralBooleanQualificationEvidenceDomain,
    checks: usize,
    mut failures: Vec<String>,
    complete: bool,
    qualified: bool,
) -> GeneralBooleanQualificationDomainEvidence {
    failures.sort();
    failures.dedup();
    GeneralBooleanQualificationDomainEvidence {
        domain,
        complete,
        qualified,
        checks,
        failures,
    }
}

fn expected_pair_tests(triangle_count: usize) -> Option<usize> {
    triangle_count
        .checked_mul(triangle_count.saturating_sub(1))
        .and_then(|value| value.checked_div(2))
}

fn pair_class_name(class: GeneralBooleanPairClass) -> &'static str {
    match class {
        GeneralBooleanPairClass::Disjoint => "disjoint",
        GeneralBooleanPairClass::Transverse => "transverse",
        GeneralBooleanPairClass::CoplanarOverlap => "coplanar_overlap",
        GeneralBooleanPairClass::Tangent => "tangent",
        GeneralBooleanPairClass::Ambiguous => "ambiguous",
    }
}

fn predicate_evidence(
    evidence: &GeneralBooleanQualificationEvidence<'_>,
) -> GeneralBooleanQualificationDomainEvidence {
    let mut failures = Vec::new();
    let mut checks = 0usize;
    let mut complete = true;
    let left_source = &evidence.ledger.left;
    let right_source = &evidence.ledger.right;
    let audits = [evidence.left_source_audit, evidence.right_source_audit];
    let sources = [left_source, right_source];
    for (index, (audit, source)) in audits.into_iter().zip(sources).enumerate() {
        checks += 1;
        if !audit.complete {
            complete = false;
            push_failure(&mut failures, format!("source audit {index} is incomplete"));
        }
        checks += 1;
        if !audit.no_self_intersections_found {
            push_failure(
                &mut failures,
                format!("source audit {index} found intersections"),
            );
        }
        checks += 1;
        if audit.triangle_count != source.triangles.len() {
            complete = false;
            push_failure(
                &mut failures,
                format!("source audit {index} triangle count disagrees"),
            );
        }
        checks += 1;
        if expected_pair_tests(audit.triangle_count) != Some(audit.pair_tests) {
            complete = false;
            push_failure(
                &mut failures,
                format!("source audit {index} pair coverage is incomplete"),
            );
        }
        checks += source.triangles.len();
        for triangle in &source.triangles {
            if !triangle.positions.into_iter().all(finite_point) || !finite_bounds(triangle.bounds)
            {
                complete = false;
                push_failure(
                    &mut failures,
                    format!("source {index} has a non-finite triangle"),
                );
                break;
            }
        }
    }
    checks += 1;
    if !evidence.ledger.tolerance.is_finite() || evidence.ledger.tolerance <= 0.0 {
        complete = false;
        push_failure(
            &mut failures,
            "contact tolerance is not finite and positive",
        );
    }
    checks += 1;
    if evidence.ledger.left.operand != crate::GeneralBooleanOperand::Left
        || evidence.ledger.right.operand != crate::GeneralBooleanOperand::Right
    {
        complete = false;
        push_failure(
            &mut failures,
            "ledger source operands are not bound left/right",
        );
    }
    let qualified = failures.is_empty()
        && evidence.result.left_qualification.complete
        && evidence.result.right_qualification.complete
        && evidence.result.left_qualification.shell_containment_checked
        && evidence
            .result
            .right_qualification
            .shell_containment_checked;
    if !qualified {
        push_failure(
            &mut failures,
            "source predicate or shell-containment qualification remains open",
        );
    }
    finish(
        GeneralBooleanQualificationEvidenceDomain::Predicate,
        checks,
        failures,
        complete,
        qualified,
    )
}

fn construction_evidence(
    evidence: &GeneralBooleanQualificationEvidence<'_>,
) -> GeneralBooleanQualificationDomainEvidence {
    let result = evidence.result;
    let mut failures = Vec::new();
    let mut checks = 0usize;
    let mut complete = true;
    checks += 1;
    if !result.complete {
        complete = false;
        push_failure(&mut failures, "result construction is incomplete");
    }
    checks += 1;
    if !result.closed_topology_checked {
        complete = false;
        push_failure(&mut failures, "result topology was not checked");
    }
    checks += 1;
    if !result.shell_containment_checked {
        complete = false;
        push_failure(&mut failures, "result shell containment was not checked");
    }
    checks += 1;
    if !result.propagated_error_checked {
        complete = false;
        push_failure(
            &mut failures,
            "result propagated error witness was not checked",
        );
    }
    checks += result.vertices.len();
    if result
        .vertices
        .iter()
        .any(|vertex| !finite_point(vertex.point))
    {
        complete = false;
        push_failure(&mut failures, "result contains a non-finite vertex");
    }
    checks += result.triangles.len();
    if result.triangles.iter().any(|triangle| {
        triangle
            .vertices
            .into_iter()
            .any(|index| index as usize >= result.vertices.len())
    }) {
        complete = false;
        push_failure(
            &mut failures,
            "result triangle references an invalid vertex",
        );
    }
    checks += result.shells.len();
    if result.shells.iter().any(|shell| {
        !shell.signed_volume.is_finite()
            || !shell.volume_error_bound.is_finite()
            || shell.volume_error_bound < 0.0
            || shell
                .triangle_indices
                .iter()
                .any(|index| *index as usize >= result.triangles.len())
    }) {
        complete = false;
        push_failure(&mut failures, "result shell contains an invalid witness");
    }
    checks += 3;
    if !result.signed_volume.is_finite()
        || !result.volume_error_bound.is_finite()
        || result.volume_error_bound < 0.0
        || !result.classification_error_bound.is_finite()
        || result.classification_error_bound < 0.0
        || !result.stitching_error_bound.is_finite()
        || result.stitching_error_bound < 0.0
        || !result.propagated_error_bound.is_finite()
        || result.propagated_error_bound < 0.0
    {
        complete = false;
        push_failure(
            &mut failures,
            "result construction witness is non-finite or negative",
        );
    }
    checks += 2;
    if !result.left_qualification.complete || !result.right_qualification.complete {
        complete = false;
        push_failure(&mut failures, "source solid qualification is incomplete");
    }
    if !result.left_qualification.shell_containment_checked
        || !result.right_qualification.shell_containment_checked
    {
        complete = false;
        push_failure(
            &mut failures,
            "source solid containment evidence is incomplete",
        );
    }
    let qualified = failures.is_empty() && evidence.output_audit.propagated_error_certified;
    if !qualified {
        push_failure(
            &mut failures,
            "exact propagated construction error certification remains open",
        );
    }
    finish(
        GeneralBooleanQualificationEvidenceDomain::Construction,
        checks,
        failures,
        complete,
        qualified,
    )
}

fn contact_evidence(
    evidence: &GeneralBooleanQualificationEvidence<'_>,
) -> GeneralBooleanQualificationDomainEvidence {
    let ledger = evidence.ledger;
    let mut failures = Vec::new();
    let mut checks = 0usize;
    let mut complete = true;
    checks += 1;
    if ledger.candidates.len() != ledger.pairs.len() {
        complete = false;
        push_failure(&mut failures, "candidate and contact pair counts disagree");
    }
    checks += 1;
    let event_count = ledger
        .pairs
        .iter()
        .filter(|pair| pair.class != GeneralBooleanPairClass::Disjoint)
        .count();
    if ledger.event_count != event_count {
        complete = false;
        push_failure(
            &mut failures,
            "contact event count disagrees with pair classes",
        );
    }
    checks += ledger.pairs.len();
    if ledger.pairs.iter().any(|pair| {
        pair.candidate.left_triangle as usize >= ledger.left.triangles.len()
            || pair.candidate.right_triangle as usize >= ledger.right.triangles.len()
    }) {
        complete = false;
        push_failure(
            &mut failures,
            "contact pair references an invalid source triangle",
        );
    }
    let mut classes = BTreeMap::<&'static str, usize>::new();
    for pair in &ledger.pairs {
        *classes.entry(pair_class_name(pair.class)).or_default() += 1;
    }
    checks += classes.len();
    if classes.contains_key("ambiguous") {
        push_failure(&mut failures, "ambiguous contact classification is present");
    }
    let qualified = failures.is_empty();
    finish(
        GeneralBooleanQualificationEvidenceDomain::Contact,
        checks,
        failures,
        complete,
        qualified,
    )
}

fn output_evidence(
    evidence: &GeneralBooleanQualificationEvidence<'_>,
) -> GeneralBooleanQualificationDomainEvidence {
    let output = evidence.output_audit;
    let mut failures = Vec::new();
    let mut checks = 0usize;
    let mut complete = true;
    checks += 1;
    if !output.complete {
        complete = false;
        push_failure(&mut failures, "represented output audit is incomplete");
    }
    checks += 1;
    if output.positions_f32.len() != evidence.result.vertices.len() {
        complete = false;
        push_failure(
            &mut failures,
            "rounded output vertex count disagrees with result",
        );
    }
    let checks_flags = [
        (output.f64_finite_checked, "f64 finiteness"),
        (output.f64_topology_checked, "f64 topology"),
        (output.f64_embedding_checked, "f64 embedding"),
        (output.f32_finite_checked, "f32 finiteness"),
        (output.f32_roundtrip_checked, "f32 roundtrip"),
        (output.roundtrip_interval_checked, "roundtrip interval"),
        (
            output.vertex_separation_interval_checked,
            "vertex separation interval",
        ),
        (
            output.triangle_altitude_interval_checked,
            "triangle altitude interval",
        ),
        (output.f32_topology_checked, "f32 topology"),
        (output.feature_separation_checked, "feature separation"),
        (output.provenance_checked, "provenance"),
        (
            output.triangle_orientation_interval_checked,
            "triangle orientation interval",
        ),
    ];
    checks += checks_flags.len();
    for (checked, label) in checks_flags {
        if !checked {
            complete = false;
            push_failure(&mut failures, format!("{label} was not checked"));
        }
    }
    checks += 2;
    if !output.max_roundtrip_error.is_finite()
        || !output.max_roundtrip_interval_bound.is_finite()
        || !output.min_vertex_separation_lower_bound.is_finite()
        || !output.max_vertex_separation_interval_width.is_finite()
        || !output.min_triangle_altitude_lower_bound.is_finite()
        || !output.max_triangle_altitude_interval_width.is_finite()
        || !output.min_vertex_face_separation_lower_bound.is_finite()
        || !output.min_edge_edge_separation_lower_bound.is_finite()
        || !output.min_triangle_orientation_lower_bound.is_finite()
    {
        complete = false;
        push_failure(&mut failures, "output audit contains a non-finite witness");
    }
    let qualified = failures.is_empty()
        && output.propagated_error_certified
        && output.output_geometry_qualified;
    if !qualified {
        push_failure(
            &mut failures,
            "represented output or propagated-error qualification remains open",
        );
    }
    finish(
        GeneralBooleanQualificationEvidenceDomain::Output,
        checks,
        failures,
        complete,
        qualified,
    )
}

impl GeneralBooleanQualificationEvidenceMatrix {
    /// Build the detailed evidence matrix from the same immutable inputs as
    /// the compact qualification report.
    pub fn from_evidence(evidence: GeneralBooleanQualificationEvidence<'_>) -> Result<Self> {
        // Keep the compact report as the canonical malformed-input gate.
        let _ = GeneralBooleanQualificationReport::from_evidence(
            GeneralBooleanQualificationEvidence {
                left: evidence.left,
                right: evidence.right,
                ledger: evidence.ledger,
                left_source_audit: evidence.left_source_audit,
                right_source_audit: evidence.right_source_audit,
                result: evidence.result,
                output_audit: evidence.output_audit,
                apply_plan: evidence.apply_plan,
            },
        )?;
        let predicate = predicate_evidence(&evidence);
        let construction = construction_evidence(&evidence);
        let contact = contact_evidence(&evidence);
        let output = output_evidence(&evidence);
        let all_complete =
            predicate.complete && construction.complete && contact.complete && output.complete;
        let all_qualified =
            predicate.qualified && construction.qualified && contact.qualified && output.qualified;
        let publication_ready = false;
        let mutation_ready = false;
        let mut matrix = Self {
            version: GENERAL_BOOLEAN_QUALIFICATION_EVIDENCE_VERSION,
            predicate,
            construction,
            contact,
            output,
            all_complete,
            all_qualified,
            publication_ready,
            mutation_ready,
            digest: String::new(),
        };
        matrix.digest = digest(&MatrixIdentity {
            version: matrix.version,
            predicate: &matrix.predicate,
            construction: &matrix.construction,
            contact: &matrix.contact,
            output: &matrix.output,
            all_complete: matrix.all_complete,
            all_qualified: matrix.all_qualified,
            publication_ready: matrix.publication_ready,
            mutation_ready: matrix.mutation_ready,
        })?;
        Ok(matrix)
    }
}
