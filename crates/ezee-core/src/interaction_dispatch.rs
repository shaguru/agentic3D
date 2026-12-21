//! Metadata-only dispatch planning for shared human and agent controls.
//!
//! The existing interaction contract describes the vocabulary and proposed
//! shortcut profiles. This module adds the next boundary: resolve one profile
//! and one human/agent input into a deterministic plan while refusing to call
//! a command, mutate a scene, allocate IDs, or write history.

use crate::{interaction_commands, InteractionCommandDescriptor};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

/// Version of the metadata-only dispatch planning contract.
pub const INTERACTION_DISPATCH_VERSION: u32 = 1;

/// Human shortcut profile used while resolving a dispatch request.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionProfile {
    ThreeDsMax,
    Blender,
    Maya,
}

impl InteractionProfile {
    /// Parse a stable profile name or a familiar display alias.
    pub fn parse(value: &str) -> Result<Self, InteractionDispatchError> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "3ds_max" | "max" | "three_ds_max" => Ok(Self::ThreeDsMax),
            "blender" => Ok(Self::Blender),
            "maya" => Ok(Self::Maya),
            other => Err(InteractionDispatchError::UnknownProfile(other.to_owned())),
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::ThreeDsMax => "3ds_max",
            Self::Blender => "blender",
            Self::Maya => "maya",
        }
    }
}

/// The requested interaction state. All states currently produce a plan only.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionDispatchIntent {
    Preview,
    Apply,
    Reset,
    Cancel,
}

/// One human or agent input used to resolve a command descriptor.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionDispatchInput {
    /// Stable agent alias, such as `bevel` or `loop_cut`.
    #[serde(default)]
    pub agent_invocation: Option<String>,
    /// Human shortcut, such as `Ctrl+B`.
    #[serde(default)]
    pub hotkey: Option<String>,
}

/// A request to resolve a control into a read-only dispatch plan.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionDispatchRequest {
    pub profile: InteractionProfile,
    pub intent: InteractionDispatchIntent,
    pub input: InteractionDispatchInput,
}

/// The result of resolving a request. It is descriptive and cannot execute.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionDispatchPlan {
    pub version: u32,
    pub profile: InteractionProfile,
    pub profile_key: String,
    pub intent: InteractionDispatchIntent,
    pub command: String,
    pub agent_invocation: String,
    pub input_kind: String,
    pub input_value: String,
    pub descriptor_kind: String,
    pub read_only: bool,
    pub execution_available: bool,
    pub mutation_available: bool,
    pub unavailable_reasons: Vec<String>,
}

/// Stable errors for unknown, conflicting, or malformed dispatch requests.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum InteractionDispatchError {
    #[error("unknown interaction profile {0}")]
    UnknownProfile(String),
    #[error("unknown interaction command or agent alias {0}")]
    UnknownCommand(String),
    #[error("unknown hotkey {hotkey} in profile {profile}")]
    UnknownHotkey { profile: String, hotkey: String },
    #[error("hotkey {hotkey} is ambiguous in profile {profile}: {commands:?}")]
    AmbiguousHotkey {
        profile: String,
        hotkey: String,
        commands: Vec<String>,
    },
    #[error("interaction input must contain an agent_invocation or hotkey")]
    InvalidInput,
    #[error("agent alias {agent} and hotkey {hotkey} resolve to different commands")]
    ConflictingInputs { agent: String, hotkey: String },
}

/// Return the proposed bindings for a profile in canonical command order.
pub fn interaction_profile_bindings(
    profile: InteractionProfile,
) -> &'static [(&'static str, &'static [&'static str])] {
    match profile {
        InteractionProfile::ThreeDsMax => &[
            ("bevel", &["Ctrl+B"]),
            ("extrude", &["E"]),
            ("loop", &["Ctrl+R"]),
            ("inset", &["I"]),
            ("transform", &["W", "E", "R"]),
            ("boolean_preview", &["Ctrl+Shift+B"]),
        ],
        InteractionProfile::Blender => &[
            ("bevel", &["Ctrl+B"]),
            ("extrude", &["E"]),
            ("loop", &["Ctrl+R"]),
            ("inset", &["I"]),
            ("transform", &["G", "R", "S"]),
            ("boolean_preview", &["Ctrl+Shift+B"]),
        ],
        InteractionProfile::Maya => &[
            ("bevel", &["Ctrl+B"]),
            ("extrude", &["Ctrl+E"]),
            ("loop", &["Ctrl+Shift+X"]),
            ("inset", &["I"]),
            ("transform", &["W", "E", "R"]),
            ("boolean_preview", &["Ctrl+Shift+B"]),
        ],
    }
}

fn normalize_hotkey(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("")
        .to_ascii_uppercase()
}

fn descriptor_for_alias(alias: &str) -> Option<&'static InteractionCommandDescriptor> {
    let normalized = alias.trim().to_ascii_lowercase();
    interaction_commands().iter().find(|descriptor| {
        descriptor.name == normalized || descriptor.agent_invocation == normalized
    })
}

fn descriptor_for_hotkey(
    profile: InteractionProfile,
    hotkey: &str,
) -> Result<&'static InteractionCommandDescriptor, InteractionDispatchError> {
    let normalized = normalize_hotkey(hotkey);
    let mut matches = interaction_profile_bindings(profile)
        .iter()
        .filter(|(_, bindings)| {
            bindings
                .iter()
                .any(|binding| normalize_hotkey(binding) == normalized)
        })
        .filter_map(|(command, _)| descriptor_for_alias(command))
        .collect::<Vec<_>>();
    matches.sort_by_key(|descriptor| descriptor.name);
    matches.dedup_by_key(|descriptor| descriptor.name);
    match matches.as_slice() {
        [] => Err(InteractionDispatchError::UnknownHotkey {
            profile: profile.key().to_owned(),
            hotkey: hotkey.trim().to_owned(),
        }),
        [descriptor] => Ok(*descriptor),
        descriptors => Err(InteractionDispatchError::AmbiguousHotkey {
            profile: profile.key().to_owned(),
            hotkey: hotkey.trim().to_owned(),
            commands: descriptors
                .iter()
                .map(|descriptor| descriptor.name.to_owned())
                .collect(),
        }),
    }
}

/// Resolve a request without dispatching it to a command or native action.
pub fn plan_interaction_dispatch(
    request: &InteractionDispatchRequest,
) -> Result<InteractionDispatchPlan, InteractionDispatchError> {
    let agent = request
        .input
        .agent_invocation
        .as_deref()
        .filter(|value| !value.trim().is_empty());
    let hotkey = request
        .input
        .hotkey
        .as_deref()
        .filter(|value| !value.trim().is_empty());
    if agent.is_none() && hotkey.is_none() {
        return Err(InteractionDispatchError::InvalidInput);
    }

    let (descriptor, input_kind, input_value) = match (agent, hotkey) {
        (Some(alias), None) => (
            descriptor_for_alias(alias)
                .ok_or_else(|| InteractionDispatchError::UnknownCommand(alias.trim().to_owned()))?,
            "agent_invocation",
            alias.trim().to_owned(),
        ),
        (None, Some(key)) => {
            let descriptor = descriptor_for_hotkey(request.profile, key)?;
            (descriptor, "hotkey", key.trim().to_owned())
        }
        (Some(alias), Some(key)) => {
            let alias_descriptor = descriptor_for_alias(alias)
                .ok_or_else(|| InteractionDispatchError::UnknownCommand(alias.trim().to_owned()))?;
            let hotkey_descriptor = descriptor_for_hotkey(request.profile, key)?;
            if alias_descriptor.name != hotkey_descriptor.name {
                return Err(InteractionDispatchError::ConflictingInputs {
                    agent: alias.trim().to_owned(),
                    hotkey: key.trim().to_owned(),
                });
            }
            (
                alias_descriptor,
                "agent_and_hotkey",
                format!("{}|{}", alias.trim(), key.trim()),
            )
        }
        (None, None) => unreachable!("the input cardinality was checked above"),
    };

    let mut unavailable_reasons = vec!["interaction_dispatcher_unavailable".to_owned()];
    match request.intent {
        InteractionDispatchIntent::Preview => {
            unavailable_reasons.push("preview_execution_unavailable".to_owned())
        }
        InteractionDispatchIntent::Apply => {
            unavailable_reasons.push("transactional_apply_unavailable".to_owned())
        }
        InteractionDispatchIntent::Reset => {
            unavailable_reasons.push("reset_mutation_unavailable".to_owned())
        }
        InteractionDispatchIntent::Cancel => {
            unavailable_reasons.push("cancel_transport_unavailable".to_owned())
        }
    }
    unavailable_reasons.sort();

    Ok(InteractionDispatchPlan {
        version: INTERACTION_DISPATCH_VERSION,
        profile: request.profile,
        profile_key: request.profile.key().to_owned(),
        intent: request.intent,
        command: descriptor.name.to_owned(),
        agent_invocation: descriptor.agent_invocation.to_owned(),
        input_kind: input_kind.to_owned(),
        input_value,
        descriptor_kind: descriptor.kind.to_owned(),
        read_only: descriptor.read_only,
        execution_available: false,
        mutation_available: false,
        unavailable_reasons,
    })
}

/// Build a compact discovery document for agents and human control surfaces.
pub fn interaction_dispatch_contract() -> Value {
    let profiles = [
        InteractionProfile::ThreeDsMax,
        InteractionProfile::Blender,
        InteractionProfile::Maya,
    ]
    .into_iter()
    .map(|profile| {
        let bindings = interaction_profile_bindings(profile)
            .iter()
            .map(|(command, keys)| (command.to_string(), json!(keys)))
            .collect::<serde_json::Map<_, _>>();
        (
            profile.key().to_owned(),
            json!({
                "bindings": bindings,
                "status": "proposed_compatibility"
            }),
        )
    })
    .collect::<serde_json::Map<_, _>>();
    json!({
        "version": INTERACTION_DISPATCH_VERSION,
        "status": "plan_only",
        "execution_available": false,
        "mutation_available": false,
        "conflict_policy": "reject_and_explain",
        "intents": ["preview", "apply", "reset", "cancel"],
        "profiles": profiles
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(
        profile: InteractionProfile,
        intent: InteractionDispatchIntent,
        input: InteractionDispatchInput,
    ) -> InteractionDispatchRequest {
        InteractionDispatchRequest {
            profile,
            intent,
            input,
        }
    }

    #[test]
    fn agent_alias_resolves_to_a_read_only_plan() {
        let plan = plan_interaction_dispatch(&request(
            InteractionProfile::Blender,
            InteractionDispatchIntent::Preview,
            InteractionDispatchInput {
                agent_invocation: Some("loop_cut".into()),
                hotkey: None,
            },
        ))
        .unwrap();
        assert_eq!(plan.command, "loop");
        assert_eq!(plan.agent_invocation, "loop_cut");
        assert!(!plan.execution_available);
        assert!(!plan.mutation_available);
        assert!(plan
            .unavailable_reasons
            .contains(&"preview_execution_unavailable".to_owned()));
    }

    #[test]
    fn hotkey_resolution_is_profile_specific_and_normalized() {
        let blender = plan_interaction_dispatch(&request(
            InteractionProfile::Blender,
            InteractionDispatchIntent::Preview,
            InteractionDispatchInput {
                agent_invocation: None,
                hotkey: Some(" ctrl + b ".into()),
            },
        ))
        .unwrap();
        assert_eq!(blender.command, "bevel");
        let maya = plan_interaction_dispatch(&request(
            InteractionProfile::Maya,
            InteractionDispatchIntent::Preview,
            InteractionDispatchInput {
                agent_invocation: None,
                hotkey: Some("CTRL+E".into()),
            },
        ))
        .unwrap();
        assert_eq!(maya.command, "extrude");
    }

    #[test]
    fn max_collision_is_rejected_with_explanation() {
        let error = plan_interaction_dispatch(&request(
            InteractionProfile::ThreeDsMax,
            InteractionDispatchIntent::Preview,
            InteractionDispatchInput {
                agent_invocation: None,
                hotkey: Some("E".into()),
            },
        ))
        .unwrap_err();
        assert!(matches!(
            error,
            InteractionDispatchError::AmbiguousHotkey { ref commands, .. }
                if commands == &vec!["extrude".to_owned(), "transform".to_owned()]
        ));
    }

    #[test]
    fn unknown_and_conflicting_inputs_are_refused() {
        let unknown = plan_interaction_dispatch(&request(
            InteractionProfile::Blender,
            InteractionDispatchIntent::Apply,
            InteractionDispatchInput {
                agent_invocation: Some("weld_everything".into()),
                hotkey: None,
            },
        ))
        .unwrap_err();
        assert!(matches!(
            unknown,
            InteractionDispatchError::UnknownCommand(_)
        ));

        let conflicting = plan_interaction_dispatch(&request(
            InteractionProfile::Maya,
            InteractionDispatchIntent::Reset,
            InteractionDispatchInput {
                agent_invocation: Some("bevel".into()),
                hotkey: Some("E".into()),
            },
        ))
        .unwrap_err();
        assert!(matches!(
            conflicting,
            InteractionDispatchError::ConflictingInputs { .. }
        ));

        let consistent = plan_interaction_dispatch(&request(
            InteractionProfile::Maya,
            InteractionDispatchIntent::Preview,
            InteractionDispatchInput {
                agent_invocation: Some("bevel".into()),
                hotkey: Some("Ctrl+B".into()),
            },
        ))
        .unwrap();
        assert_eq!(consistent.input_kind, "agent_and_hotkey");
    }

    #[test]
    fn apply_reset_cancel_states_are_explicitly_unavailable() {
        for intent in [
            InteractionDispatchIntent::Apply,
            InteractionDispatchIntent::Reset,
            InteractionDispatchIntent::Cancel,
        ] {
            let plan = plan_interaction_dispatch(&request(
                InteractionProfile::Blender,
                intent,
                InteractionDispatchInput {
                    agent_invocation: Some("bevel".into()),
                    hotkey: None,
                },
            ))
            .unwrap();
            assert!(!plan.execution_available);
            assert!(!plan.mutation_available);
            assert_eq!(plan.profile_key, "blender");
        }
    }

    #[test]
    fn discovery_contract_is_versioned_and_has_three_profiles() {
        let document = interaction_dispatch_contract();
        assert_eq!(document["version"], INTERACTION_DISPATCH_VERSION);
        assert_eq!(document["status"], "plan_only");
        assert_eq!(document["profiles"].as_object().unwrap().len(), 3);
        assert_eq!(document["intents"].as_array().unwrap().len(), 4);
    }
}
