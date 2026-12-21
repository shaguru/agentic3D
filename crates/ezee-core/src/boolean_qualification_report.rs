//! Deterministic cross-layer qualification reporting for generalized Boolean.
//!
//! This module joins already-produced source, contact, result, output, and
//! Apply evidence into one stable report. It is deliberately a reporting
//! boundary: it does not certify arbitrary CSG geometry, publish a candidate,
//! or mutate a scene.

use crate::{
    EzeeError, GeneralBooleanLedger, GeneralBooleanMeshApplyPlan, GeneralBooleanOutputAudit,
    GeneralBooleanPairClass, GeneralBooleanResult, GeneralBooleanSelfIntersectionAudit, Mesh,
    Result,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const GENERAL_BOOLEAN_QUALIFICATION_REPORT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeneralBooleanQualificationScaleClass {
    FiniteNormal,
    FiniteExtreme,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanQualificationGate {
    pub name: String,
    pub satisfied: bool,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanQualificationReport {
    pub version: u32,
    pub operation: crate::GeneralBooleanResultOperation,
    pub scale_class: GeneralBooleanQualificationScaleClass,
    pub source_digest: String,
    pub ledger_digest: String,
    pub result_digest: String,
    pub output_audit_digest: String,
    pub apply_plan_digest: String,
    pub contact_classes: Vec<String>,
    pub source_audits_complete: bool,
    pub result_complete: bool,
    pub output_audit_complete: bool,
    pub apply_plan_complete: bool,
    pub gates: Vec<GeneralBooleanQualificationGate>,
    pub publication_ready: bool,
    pub mutation_ready: bool,
    pub digest: String,
}

#[derive(Serialize)]
struct ReportIdentity<'a> {
    version: u32,
    operation: crate::GeneralBooleanResultOperation,
    scale_class: GeneralBooleanQualificationScaleClass,
    source_digest: &'a str,
    ledger_digest: &'a str,
    result_digest: &'a str,
    output_audit_digest: &'a str,
    apply_plan_digest: &'a str,
    contact_classes: &'a [String],
    source_audits_complete: bool,
    result_complete: bool,
    output_audit_complete: bool,
    apply_plan_complete: bool,
    gates: &'a [GeneralBooleanQualificationGate],
    publication_ready: bool,
    mutation_ready: bool,
}

/// Independent evidence inputs bound into one qualification report.
pub struct GeneralBooleanQualificationEvidence<'a> {
    pub left: &'a Mesh,
    pub right: &'a Mesh,
    pub ledger: &'a GeneralBooleanLedger,
    pub left_source_audit: &'a GeneralBooleanSelfIntersectionAudit,
    pub right_source_audit: &'a GeneralBooleanSelfIntersectionAudit,
    pub result: &'a GeneralBooleanResult,
    pub output_audit: &'a GeneralBooleanOutputAudit,
    pub apply_plan: &'a GeneralBooleanMeshApplyPlan,
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!(
        "general Boolean qualification report: {}",
        message.into()
    ))
}

fn digest<T: Serialize>(value: &T, label: &str) -> Result<String> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| invalid(format!("{label} serialization failed: {error}")))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn source_scale(
    left: &Mesh,
    right: &Mesh,
    result: &GeneralBooleanResult,
) -> Result<GeneralBooleanQualificationScaleClass> {
    let mut maximum = 0.0_f64;
    for mesh in [left, right] {
        for vertex in &mesh.vertices {
            for coordinate in vertex.position {
                if !coordinate.is_finite() {
                    return Err(invalid("non-finite source coordinate"));
                }
                maximum = maximum.max(f64::from(coordinate.abs()));
            }
        }
    }
    for vertex in &result.vertices {
        for coordinate in vertex.point {
            if !coordinate.is_finite() {
                return Err(invalid("non-finite result coordinate"));
            }
            maximum = maximum.max(coordinate.abs());
        }
    }
    if !result.signed_volume.is_finite()
        || !result.volume_error_bound.is_finite()
        || !result.classification_error_bound.is_finite()
        || !result.stitching_error_bound.is_finite()
        || !result.propagated_error_bound.is_finite()
    {
        return Err(invalid("non-finite result witness"));
    }
    Ok(if maximum > 1.0e6 {
        GeneralBooleanQualificationScaleClass::FiniteExtreme
    } else {
        GeneralBooleanQualificationScaleClass::FiniteNormal
    })
}

fn contact_classes(ledger: &GeneralBooleanLedger) -> Vec<String> {
    let mut classes = BTreeSet::new();
    for pair in &ledger.pairs {
        let class = match pair.class {
            GeneralBooleanPairClass::Disjoint => "disjoint",
            GeneralBooleanPairClass::Transverse => "transverse",
            GeneralBooleanPairClass::CoplanarOverlap => "coplanar_overlap",
            GeneralBooleanPairClass::Tangent => "tangent",
            GeneralBooleanPairClass::Ambiguous => "ambiguous",
        };
        classes.insert(class.to_owned());
    }
    classes.into_iter().collect()
}

fn gate(name: &str, satisfied: bool, mut reasons: Vec<String>) -> GeneralBooleanQualificationGate {
    reasons.sort();
    reasons.dedup();
    GeneralBooleanQualificationGate {
        name: name.to_owned(),
        satisfied,
        reasons,
    }
}

impl GeneralBooleanQualificationReport {
    /// Build a stable report from independently generated evidence.
    ///
    /// The function rejects malformed or incomplete evidence before creating
    /// a report. A complete report can still contain unsatisfied gates: the
    /// current evaluator intentionally leaves publication and mutation false.
    pub fn from_evidence(evidence: GeneralBooleanQualificationEvidence<'_>) -> Result<Self> {
        let GeneralBooleanQualificationEvidence {
            left,
            right,
            ledger,
            left_source_audit,
            right_source_audit,
            result,
            output_audit,
            apply_plan,
        } = evidence;
        if !result.complete {
            return Err(invalid("result evidence is incomplete"));
        }
        if !output_audit.complete {
            return Err(invalid("output audit evidence is incomplete"));
        }
        if !apply_plan.complete {
            return Err(invalid("Apply-plan evidence is incomplete"));
        }
        if !left_source_audit.complete || !right_source_audit.complete {
            return Err(invalid("source audit evidence is incomplete"));
        }
        if left_source_audit.operand != crate::GeneralBooleanOperand::Left
            || right_source_audit.operand != crate::GeneralBooleanOperand::Right
        {
            return Err(invalid("source audit operands are not bound left/right"));
        }
        if apply_plan.operation != result.operation {
            return Err(invalid(
                "Apply-plan operation disagrees with result operation",
            ));
        }
        if ledger.left.triangles.is_empty() || ledger.right.triangles.is_empty() {
            return Err(invalid("contact ledger has no source triangles"));
        }
        let source_digest = digest(&(left, right), "source")?;
        let ledger_digest = digest(ledger, "contact ledger")?;
        let result_digest = digest(result, "result")?;
        let output_audit_digest = digest(output_audit, "output audit")?;
        let apply_plan_digest = digest(apply_plan, "Apply plan")?;
        let scale_class = source_scale(left, right, result)?;
        let contact_classes = contact_classes(ledger);

        let source_clean = left_source_audit.no_self_intersections_found
            && right_source_audit.no_self_intersections_found;
        let contact_clean = !contact_classes.iter().any(|class| class == "ambiguous");
        let construction_checked = result.propagated_error_checked;
        let propagated_error_certified = output_audit.propagated_error_certified;
        let output_geometry_qualified = output_audit.output_geometry_qualified;
        let apply_available = apply_plan.can_apply;

        let gates = vec![
            gate(
                "source_predicates",
                source_clean,
                if source_clean {
                    Vec::new()
                } else {
                    vec!["source self-intersection findings remain".to_owned()]
                },
            ),
            gate(
                "contact_classification",
                contact_clean,
                if contact_clean {
                    Vec::new()
                } else {
                    vec!["ambiguous contact class is present".to_owned()]
                },
            ),
            gate(
                "construction_intervals",
                construction_checked,
                if construction_checked {
                    vec![
                        "finite construction witness checked; exact enclosure remains open"
                            .to_owned(),
                    ]
                } else {
                    vec!["construction witness was not checked".to_owned()]
                },
            ),
            gate(
                "propagated_error_certified",
                propagated_error_certified,
                if propagated_error_certified {
                    Vec::new()
                } else {
                    vec![
                        "exact predicate and construction error enclosure is not certified"
                            .to_owned(),
                    ]
                },
            ),
            gate(
                "output_geometry_qualified",
                output_geometry_qualified,
                if output_geometry_qualified {
                    Vec::new()
                } else {
                    vec!["represented output audit remains diagnostic-only".to_owned()]
                },
            ),
            gate(
                "transactional_apply",
                apply_available,
                if apply_available {
                    Vec::new()
                } else {
                    vec!["Apply plan is read-only or qualification gates are closed".to_owned()]
                },
            ),
        ];
        let publication_ready = gates.iter().all(|gate| gate.satisfied);
        let mutation_ready = publication_ready;
        let mut report = Self {
            version: GENERAL_BOOLEAN_QUALIFICATION_REPORT_VERSION,
            operation: result.operation,
            scale_class,
            source_digest,
            ledger_digest,
            result_digest,
            output_audit_digest,
            apply_plan_digest,
            contact_classes,
            source_audits_complete: left_source_audit.complete && right_source_audit.complete,
            result_complete: result.complete,
            output_audit_complete: output_audit.complete,
            apply_plan_complete: apply_plan.complete,
            gates,
            publication_ready,
            mutation_ready,
            digest: String::new(),
        };
        report.digest = digest(
            &ReportIdentity {
                version: report.version,
                operation: report.operation,
                scale_class: report.scale_class,
                source_digest: &report.source_digest,
                ledger_digest: &report.ledger_digest,
                result_digest: &report.result_digest,
                output_audit_digest: &report.output_audit_digest,
                apply_plan_digest: &report.apply_plan_digest,
                contact_classes: &report.contact_classes,
                source_audits_complete: report.source_audits_complete,
                result_complete: report.result_complete,
                output_audit_complete: report.output_audit_complete,
                apply_plan_complete: report.apply_plan_complete,
                gates: &report.gates,
                publication_ready: report.publication_ready,
                mutation_ready: report.mutation_ready,
            },
            "qualification report",
        )?;
        Ok(report)
    }
}
