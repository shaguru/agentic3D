//! Metadata-only command descriptors shared by human and agent surfaces.
//!
//! The executable command and native-action registries remain the source of
//! truth for payload schemas. This contract is a smaller vocabulary layer: it
//! groups equivalent scene commands and UI actions under familiar modeling
//! names, records suggested hotkey profiles, and gives agents stable aliases.
//! It intentionally does not execute commands or grant mutation permissions.

use serde::Serialize;
use serde_json::{json, Value};

pub const INTERACTION_CONTRACT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct InteractionCommandDescriptor {
    pub name: &'static str,
    pub kind: &'static str,
    pub agent_invocation: &'static str,
    pub registry_names: &'static [&'static str],
    pub read_only: bool,
    pub execute_available: bool,
    pub mutation_available: bool,
}

const COMMANDS: &[InteractionCommandDescriptor] = &[
    InteractionCommandDescriptor {
        name: "bevel",
        kind: "modeling",
        agent_invocation: "bevel",
        registry_names: &["mesh.bevel", "mesh.bevel_options", "ui.bevel"],
        read_only: false,
        execute_available: false,
        mutation_available: false,
    },
    InteractionCommandDescriptor {
        name: "extrude",
        kind: "modeling",
        agent_invocation: "extrude",
        registry_names: &["mesh.extrude", "mesh.extrude_options", "ui.extrude"],
        read_only: false,
        execute_available: false,
        mutation_available: false,
    },
    InteractionCommandDescriptor {
        name: "loop",
        kind: "modeling",
        agent_invocation: "loop_cut",
        registry_names: &[
            "mesh.loop_cut",
            "mesh.loop_cut_multiple",
            "mesh.loop_cut_offset",
            "ui.loop_cut",
        ],
        read_only: false,
        execute_available: false,
        mutation_available: false,
    },
    InteractionCommandDescriptor {
        name: "inset",
        kind: "modeling",
        agent_invocation: "inset",
        registry_names: &["mesh.inset", "mesh.inset_options", "ui.inset"],
        read_only: false,
        execute_available: false,
        mutation_available: false,
    },
    InteractionCommandDescriptor {
        name: "transform",
        kind: "transform",
        agent_invocation: "transform",
        registry_names: &["scene.transform", "ui.move", "ui.rotate", "ui.scale"],
        read_only: false,
        execute_available: false,
        mutation_available: false,
    },
    InteractionCommandDescriptor {
        name: "boolean_preview",
        kind: "preview",
        agent_invocation: "boolean_preview",
        registry_names: &["general_boolean_preview"],
        read_only: true,
        execute_available: false,
        mutation_available: false,
    },
];

/// Return the immutable descriptor list used by contract builders and tests.
pub fn interaction_commands() -> &'static [InteractionCommandDescriptor] {
    COMMANDS
}

/// Build the versioned, metadata-only human/agent interaction contract.
pub fn interaction_contract() -> Value {
    json!({
        "version": INTERACTION_CONTRACT_VERSION,
        "status": "descriptor_only",
        "read_only": true,
        "execution_available": false,
        "mutation_available": false,
        "commands": COMMANDS,
        "profiles": {
            "3ds_max": {
                "label": "3ds Max",
                "status": "proposed_compatibility",
                "bindings": {
                    "bevel": ["Ctrl+B"],
                    "extrude": ["E"],
                    "loop": ["Ctrl+R"],
                    "inset": ["I"],
                    "transform": ["W", "E", "R"],
                    "boolean_preview": ["Ctrl+Shift+B"]
                }
            },
            "blender": {
                "label": "Blender",
                "status": "proposed_compatibility",
                "bindings": {
                    "bevel": ["Ctrl+B"],
                    "extrude": ["E"],
                    "loop": ["Ctrl+R"],
                    "inset": ["I"],
                    "transform": ["G", "R", "S"],
                    "boolean_preview": ["Ctrl+Shift+B"]
                }
            },
            "maya": {
                "label": "Maya",
                "status": "proposed_compatibility",
                "bindings": {
                    "bevel": ["Ctrl+B"],
                    "extrude": ["Ctrl+E"],
                    "loop": ["Ctrl+Shift+X"],
                    "inset": ["I"],
                    "transform": ["W", "E", "R"],
                    "boolean_preview": ["Ctrl+Shift+B"]
                }
            }
        },
        "profile_policy": {
            "user_overrides": true,
            "conflicts": "reject_and_explain",
            "bindings_are_defaults": true,
            "native_execution": "separate_registry"
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn descriptors_are_unique_and_explicitly_unavailable() {
        let names: BTreeSet<_> = COMMANDS.iter().map(|entry| entry.name).collect();
        assert_eq!(names.len(), COMMANDS.len());
        assert_eq!(COMMANDS.len(), 6);
        assert!(COMMANDS
            .iter()
            .all(|entry| { !entry.execute_available && !entry.mutation_available }));
        assert!(COMMANDS
            .iter()
            .find(|entry| entry.name == "boolean_preview")
            .is_some_and(|entry| entry.read_only));
    }

    #[test]
    fn contract_contains_three_named_profiles_and_all_commands() {
        let document = interaction_contract();
        assert_eq!(document["version"], INTERACTION_CONTRACT_VERSION);
        assert_eq!(document["status"], "descriptor_only");
        assert_eq!(document["profiles"].as_object().unwrap().len(), 3);
        for profile in ["3ds_max", "blender", "maya"] {
            let bindings = document["profiles"][profile]["bindings"]
                .as_object()
                .unwrap();
            for command in [
                "bevel",
                "extrude",
                "loop",
                "inset",
                "transform",
                "boolean_preview",
            ] {
                assert!(bindings.contains_key(command), "{profile} lacks {command}");
            }
        }
        assert!(document["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["name"] == "boolean_preview" && entry["read_only"].as_bool() == Some(true)
            }));
    }
}
