//! Diagnostic aggregation of the generalized Boolean error witnesses.
//!
//! This boundary deliberately does not certify a publishable result. It joins
//! the independently checked classification, construction, stitching, volume,
//! and represented-output intervals so callers can inspect one deterministic
//! envelope and the proof obligations that remain open.

use crate::{
    EzeeError, GeneralBooleanOutputAudit, GeneralBooleanResult, GeneralBooleanResultOperation,
    Result,
};
use serde::{Deserialize, Serialize};

pub const GENERAL_BOOLEAN_PROPAGATION_ENVELOPE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneralBooleanPropagationEnvelope {
    pub version: u32,
    pub operation: GeneralBooleanResultOperation,
    pub classification_interval: [f64; 2],
    pub construction_interval: [f64; 2],
    pub stitching_interval: [f64; 2],
    pub volume_interval: [f64; 2],
    pub output_interval: [f64; 2],
    pub aggregate_interval: [f64; 2],
    pub complete: bool,
    pub certified: bool,
    pub publication_ready: bool,
    pub mutation_ready: bool,
    pub missing_proof_reasons: Vec<String>,
    pub digest: String,
}

#[derive(Serialize)]
struct EnvelopeIdentity<'a> {
    version: u32,
    operation: GeneralBooleanResultOperation,
    classification_interval: [f64; 2],
    construction_interval: [f64; 2],
    stitching_interval: [f64; 2],
    volume_interval: [f64; 2],
    output_interval: [f64; 2],
    aggregate_interval: [f64; 2],
    complete: bool,
    certified: bool,
    publication_ready: bool,
    mutation_ready: bool,
    missing_proof_reasons: &'a [String],
}

fn invalid(message: impl Into<String>) -> EzeeError {
    EzeeError::InvalidArgument(format!(
        "general Boolean propagation envelope: {}",
        message.into()
    ))
}

fn digest<T: Serialize>(value: &T) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(value)?)
        .to_hex()
        .to_string())
}

fn validate_interval(interval: [f64; 2], label: &str) -> Result<()> {
    if !interval[0].is_finite()
        || !interval[1].is_finite()
        || interval[0] < 0.0
        || interval[0] > interval[1]
    {
        return Err(invalid(format!(
            "{label} must be finite, nonnegative, and ordered"
        )));
    }
    Ok(())
}

fn outward_add(lhs: f64, rhs: f64, label: &str) -> Result<f64> {
    if !lhs.is_finite() || !rhs.is_finite() || lhs < 0.0 || rhs < 0.0 {
        return Err(invalid(format!("{label} operand is invalid")));
    }
    let sum = lhs + rhs;
    if !sum.is_finite() {
        return Err(invalid(format!("{label} addition overflow")));
    }
    let padding = (sum.abs() + 1.0) * f64::EPSILON;
    let upper = sum + padding;
    if !upper.is_finite() {
        return Err(invalid(format!("{label} outward rounding overflow")));
    }
    Ok(upper)
}

fn output_upper_bound(output: &GeneralBooleanOutputAudit) -> Result<f64> {
    let values = [
        output.max_roundtrip_interval_bound,
        output.max_vertex_separation_interval_width,
        output.max_triangle_altitude_interval_width,
    ];
    if values
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
    {
        return Err(invalid(
            "output interval witness is not finite and nonnegative",
        ));
    }
    Ok(values.into_iter().fold(0.0, f64::max))
}

/// Build one deterministic, diagnostic-only error envelope.
pub fn general_boolean_propagation_envelope(
    result: &GeneralBooleanResult,
    output: &GeneralBooleanOutputAudit,
    construction_interval: [f64; 2],
) -> Result<GeneralBooleanPropagationEnvelope> {
    validate_interval(construction_interval, "construction interval")?;
    let classification = result.classification_interval_audit()?;
    validate_interval(classification.interval, "classification interval")?;
    let stitching_interval = [0.0, result.stitching_error_bound];
    validate_interval(stitching_interval, "stitching interval")?;
    let volume_interval = [0.0, result.volume_error_bound];
    validate_interval(volume_interval, "volume interval")?;
    let output_interval = [0.0, output_upper_bound(output)?];
    validate_interval(output_interval, "output interval")?;

    let mut aggregate_upper = 0.0;
    for (label, interval) in [
        ("classification", classification.interval),
        ("construction", construction_interval),
        ("stitching", stitching_interval),
        ("volume", volume_interval),
        ("output", output_interval),
    ] {
        aggregate_upper = outward_add(aggregate_upper, interval[1], label)?;
    }

    let mut missing_proof_reasons = vec![
        "robust_predicate_enclosure".to_owned(),
        "exact_construction_root_enclosure".to_owned(),
        "represented_output_proof".to_owned(),
    ];
    if !result.propagated_error_checked {
        missing_proof_reasons.push("result_propagated_error_check".to_owned());
    }
    if !output.complete {
        missing_proof_reasons.push("represented_output_audit_complete".to_owned());
    }
    missing_proof_reasons.sort();
    missing_proof_reasons.dedup();

    let complete = result.complete && output.complete;
    let certified = false;
    let publication_ready = false;
    let mutation_ready = false;
    let mut envelope = GeneralBooleanPropagationEnvelope {
        version: GENERAL_BOOLEAN_PROPAGATION_ENVELOPE_VERSION,
        operation: result.operation,
        classification_interval: classification.interval,
        construction_interval,
        stitching_interval,
        volume_interval,
        output_interval,
        aggregate_interval: [0.0, aggregate_upper],
        complete,
        certified,
        publication_ready,
        mutation_ready,
        missing_proof_reasons,
        digest: String::new(),
    };
    envelope.digest = digest(&EnvelopeIdentity {
        version: envelope.version,
        operation: envelope.operation,
        classification_interval: envelope.classification_interval,
        construction_interval: envelope.construction_interval,
        stitching_interval: envelope.stitching_interval,
        volume_interval: envelope.volume_interval,
        output_interval: envelope.output_interval,
        aggregate_interval: envelope.aggregate_interval,
        complete: envelope.complete,
        certified: envelope.certified,
        publication_ready: envelope.publication_ready,
        mutation_ready: envelope.mutation_ready,
        missing_proof_reasons: &envelope.missing_proof_reasons,
    })?;
    Ok(envelope)
}
