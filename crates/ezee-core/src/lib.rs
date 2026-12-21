#![recursion_limit = "256"]

//! Shared document, topology, and command engine. No UI or interpreter dependency.
mod actions;
mod assets;
mod bevel;
mod boolean;
mod boolean_apply_transaction;
mod boolean_cancellation;
mod boolean_fragments;
mod boolean_general;
mod boolean_intersection;
mod boolean_mesh_result;
mod boolean_modifier;
mod boolean_modifier_scene;
mod boolean_output;
mod boolean_propagation_envelope;
mod boolean_qualification_evidence;
mod boolean_qualification_report;
mod boolean_result;
mod boolean_scene_apply_preview;
mod boolean_scene_qualification_bridge;
mod boolean_solid;
mod bridge;
mod command;
mod command_log;
mod component_transform;
mod diagnostics;
mod dissolve;
mod edge_slide;
mod gltf;
mod inset;
mod interaction_contract;
mod interaction_dispatch;
mod knife;
mod mesh;
mod obj;
mod primitives;
pub mod protocol;
mod quadrangulate;
mod registry;
mod render;
mod render_jobs;
mod render_output;
mod rolled_rim;
mod scene;
mod selection;
mod snapshot;
mod topology_edit;
mod uv;
mod uv_conformal;

pub use actions::*;
pub use assets::*;
pub use boolean::*;
pub use boolean_apply_transaction::*;
pub use boolean_fragments::*;
pub use boolean_general::*;
pub use boolean_intersection::*;
pub use boolean_mesh_result::*;
pub use boolean_modifier::*;
pub use boolean_modifier_scene::*;
pub use boolean_output::*;
pub use boolean_propagation_envelope::*;
pub use boolean_qualification_evidence::*;
pub use boolean_qualification_report::*;
pub use boolean_result::*;
pub use boolean_scene_apply_preview::*;
pub use boolean_scene_qualification_bridge::*;
pub use boolean_solid::*;
pub use command::*;
pub use command_log::*;
pub use component_transform::*;
pub use diagnostics::*;
pub use gltf::*;
pub use interaction_contract::*;
pub use interaction_dispatch::*;
pub use knife::*;
pub use mesh::*;
pub use obj::*;
pub use registry::*;
pub use render::*;
pub use render_jobs::*;
pub use render_output::*;
pub use rolled_rim::RolledRimSide;
pub use scene::*;
pub use selection::*;
use serde::{Deserialize, Serialize};
pub use snapshot::*;
use thiserror::Error;
pub use uv::*;

pub type Result<T> = std::result::Result<T, EzeeError>;

/// How a multi-edge bevel resolves the corner where several bevel planes
/// meet. `Auto` preserves the original EZEE corner patch behavior. `Patch`
/// requests that explicit triangular patch; `Sharp` omits the extra patch and
/// leaves the source clipping planes to form the corner when the resulting
/// mesh remains valid.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MiterMode {
    #[default]
    Auto,
    Patch,
    Sharp,
}

/// Explicitly opt into bevel behavior on an open source surface. The default
/// retains the original closed-manifold evaluator and its exact geometry.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BevelBoundaryMode {
    #[default]
    ClosedOnly,
    OpenInteriorEdges,
    BoundaryVertices,
}

#[derive(Debug, Error)]
pub enum EzeeError {
    #[error("object not found: {0}")]
    ObjectNotFound(u64),
    #[error("face not found: {0}")]
    FaceNotFound(u64),
    #[error("selection set not found: {0}")]
    SelectionSetNotFound(String),
    #[error("material not found: {0}")]
    MaterialNotFound(String),
    #[error("edge not found: {from} -> {to}")]
    EdgeNotFound { from: u64, to: u64 },
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    /// Internal classification for bevel construction failures that can be
    /// resolved by reducing width. The wire error remains invalid_argument.
    #[error("invalid argument: {0}")]
    BevelOverlap(String),
    /// A width failure reported by validation of a derived bevel candidate.
    /// Retain the original invalid_mesh wire code and display text.
    #[error("invalid mesh: {0}")]
    BevelMeshOverlap(String),
    #[error("invalid mesh: {0}")]
    InvalidMesh(String),
    #[error("unsupported project schema {0}; this build reads schemas 1 through 22")]
    UnsupportedSchema(u32),
    #[error("revision conflict: expected {expected}, current {actual}")]
    RevisionConflict { expected: u64, actual: u64 },
    #[error("project identity does not match the open document")]
    ProjectConflict,
    #[error("modifier not found: {0}")]
    ModifierNotFound(u64),
    #[error("modifier {modifier_id} evaluation failed: {message}")]
    ModifierEvaluation { modifier_id: u64, message: String },
    #[error("render cancelled")]
    RenderCancelled,
    #[error("{0}")]
    History(String),
    #[error("command log: {0}")]
    CommandLog(String),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct ErrorInfo {
    pub code: &'static str,
    pub message: String,
}

impl EzeeError {
    pub fn info(&self) -> ErrorInfo {
        let code = match self {
            Self::ObjectNotFound(_) => "object_not_found",
            Self::FaceNotFound(_) => "face_not_found",
            Self::SelectionSetNotFound(_) => "selection_set_not_found",
            Self::MaterialNotFound(_) => "material_not_found",
            Self::EdgeNotFound { .. } => "edge_not_found",
            Self::InvalidArgument(_) | Self::BevelOverlap(_) => "invalid_argument",
            Self::InvalidMesh(_) | Self::BevelMeshOverlap(_) => "invalid_mesh",
            Self::UnsupportedSchema(_) => "unsupported_schema",
            Self::RevisionConflict { .. } => "revision_conflict",
            Self::ProjectConflict => "project_conflict",
            Self::ModifierNotFound(_) => "modifier_not_found",
            Self::ModifierEvaluation { .. } => "modifier_evaluation_failed",
            Self::RenderCancelled => "render_cancelled",
            Self::History(_) => "history_empty",
            Self::CommandLog(_) => "command_log",
            Self::Io(_) => "io_error",
            Self::Json(_) => "invalid_json",
        };
        ErrorInfo {
            code,
            message: self.to_string(),
        }
    }
}
