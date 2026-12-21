use ezee_core::{
    interaction_dispatch_contract, plan_interaction_dispatch, InteractionDispatchError,
    InteractionDispatchInput, InteractionDispatchIntent, InteractionDispatchRequest,
    InteractionProfile, INTERACTION_DISPATCH_VERSION,
};

#[test]
fn public_dispatch_plan_resolves_agent_alias_without_execution() {
    let plan = plan_interaction_dispatch(&InteractionDispatchRequest {
        profile: InteractionProfile::Blender,
        intent: InteractionDispatchIntent::Preview,
        input: InteractionDispatchInput {
            agent_invocation: Some("bevel".into()),
            hotkey: None,
        },
    })
    .unwrap();
    assert_eq!(plan.command, "bevel");
    assert!(!plan.execution_available);
    assert!(!plan.mutation_available);
}

#[test]
fn public_dispatch_plan_explains_profile_conflicts_and_unknowns() {
    let collision = plan_interaction_dispatch(&InteractionDispatchRequest {
        profile: InteractionProfile::ThreeDsMax,
        intent: InteractionDispatchIntent::Apply,
        input: InteractionDispatchInput {
            agent_invocation: None,
            hotkey: Some("E".into()),
        },
    })
    .unwrap_err();
    assert!(matches!(
        collision,
        InteractionDispatchError::AmbiguousHotkey { .. }
    ));

    let unknown = plan_interaction_dispatch(&InteractionDispatchRequest {
        profile: InteractionProfile::Maya,
        intent: InteractionDispatchIntent::Cancel,
        input: InteractionDispatchInput {
            agent_invocation: Some("does_not_exist".into()),
            hotkey: None,
        },
    })
    .unwrap_err();
    assert!(matches!(
        unknown,
        InteractionDispatchError::UnknownCommand(_)
    ));
}

#[test]
fn public_discovery_document_is_read_only_and_versioned() {
    let document = interaction_dispatch_contract();
    assert_eq!(document["version"], INTERACTION_DISPATCH_VERSION);
    assert_eq!(document["status"], "plan_only");
    assert_eq!(document["execution_available"], false);
    assert_eq!(document["mutation_available"], false);
    assert_eq!(document["profiles"].as_object().unwrap().len(), 3);
}
