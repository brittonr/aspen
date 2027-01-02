//! The lifecycle state machine: decision records pinned against the base-checkout capture (commit
//! `493563368`), and the guard and binding denials.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use super::aid::*;
use super::journey::*;
use crate::extension::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Kind = PluginLifecycleEvaluationKind;

struct Expected {
    decision: &'static str,
    value_ref: &'static str,
    states: (PluginLifecycleState, PluginLifecycleEvent, PluginLifecycleState),
    side_effect: &'static str,
    diagnostics: &'static str,
}

fn expect(name: &str, input: &PluginLifecycleStateInput<'_>, expected: &Expected) {
    let decision = evaluate_plugin_lifecycle_state(input).expect(name);
    assert_eq!(decision.decision, expected.decision, "{name}");
    assert_eq!(hash(&decision.value), format!("blake3:{}", expected.value_ref), "{name}");
    assert_eq!((decision.prior_state, decision.event, decision.next_state), expected.states, "{name}");
    assert_eq!(decision.side_effect_class, expected.side_effect, "{name}");
    assert_eq!(decision.diagnostics.join("|"), expected.diagnostics, "{name}");
}

#[test]
fn complete_and_activation_decisions_match_the_shell() {
    let trace = trace();
    let complete = trace.input(Kind::CompleteTrace);
    expect("complete", &complete, &Expected {
        decision: PLUGIN_DECISION_PASS,
        value_ref: "4f4b71997fe48f360c4bf42496ad7f45d7632c2db2f0c01ac2a5780b35852c57",
        states: (
            PluginLifecycleState::ManifestDeclared,
            PluginLifecycleEvent::CompleteTrace,
            PluginLifecycleState::Upgraded,
        ),
        side_effect: "trace-replay",
        diagnostics: "",
    });
    let decision = evaluate_plugin_lifecycle_state(&complete).expect("complete");
    assert_eq!((decision.side_effect_authorized, decision.authority_closed), (true, true));
    assert!(decision.guard_refs.contains(&trace.install.receipt_ref));
    let activation = PluginLifecycleStateInput {
        activation: None,
        hostcall: None,
        removal: None,
        upgrade: None,
        ..trace.input(Kind::ActivationRequest)
    };
    expect("activation", &activation, &Expected {
        decision: PLUGIN_DECISION_DENY,
        value_ref: "7a426857b3bb03830dee98dee9f91d3025c0e1dd874c8e12355b146b8ae67078",
        states: (PluginLifecycleState::Permitted, PluginLifecycleEvent::Activate, PluginLifecycleState::Permitted),
        side_effect: "none",
        diagnostics: "",
    });
    let missing = PluginLifecycleStateInput {
        install: None,
        ..complete
    };
    expect("no-install", &missing, &Expected {
        decision: PLUGIN_DECISION_DENY,
        value_ref: "ca29168b71418fb7a3c4d5d9d302499512762107a9d937aae445d3e6d96979a2",
        states: (
            PluginLifecycleState::ManifestDeclared,
            PluginLifecycleEvent::CompleteTrace,
            PluginLifecycleState::ManifestDeclared,
        ),
        side_effect: "none",
        diagnostics: "plugin lifecycle install receipt missing",
    });
}

#[test]
fn hostcall_decisions_match_the_shell() {
    let trace = trace();
    let after_removal = PluginLifecycleStateInput {
        upgrade: None,
        ..trace.input(Kind::HostcallRequest)
    };
    expect("after-removal", &after_removal, &Expected {
        decision: PLUGIN_DECISION_DENY,
        value_ref: "8e572f6e7b43cdedc288a234fddc0ed71b196ff1fdb764d9fb28a944ce8bb214",
        states: (PluginLifecycleState::Removed, PluginLifecycleEvent::Hostcall, PluginLifecycleState::Removed),
        side_effect: "none",
        diagnostics: "plugin lifecycle authority closed by removal",
    });
    let unpermitted = PluginLifecycleStateInput {
        permission: None,
        removal: None,
        upgrade: None,
        ..trace.input(Kind::HostcallRequest)
    };
    expect("no-permission", &unpermitted, &Expected {
        decision: PLUGIN_DECISION_DENY,
        value_ref: "94dcc1c76d8853ec60130592dc4715a96d4a2404c8924a85cae67f6a8d568104",
        states: (PluginLifecycleState::Healthy, PluginLifecycleEvent::Hostcall, PluginLifecycleState::Healthy),
        side_effect: "none",
        diagnostics: "plugin lifecycle permission receipt missing",
    });
}

#[test]
fn removal_and_swap_decisions_match_the_shell() {
    let trace = trace();
    let removal = PluginLifecycleStateInput {
        hostcall: None,
        upgrade: None,
        ..trace.input(Kind::RemovalRequest)
    };
    expect("removal", &removal, &Expected {
        decision: PLUGIN_DECISION_DENY,
        value_ref: "d9672f3c2304a59c54c6835a38a088166dc869a6ea4e66cb4ac1043c6e1f2592",
        states: (PluginLifecycleState::Removed, PluginLifecycleEvent::Remove, PluginLifecycleState::Removed),
        side_effect: "none",
        diagnostics: "",
    });
    let recovery = r("recovery");
    let swap = PluginLifecycleStateInput {
        removal: None,
        recovery_receipt_ref: Some(&recovery),
        ..trace.input(Kind::UpgradeRequest)
    };
    expect("swap", &swap, &Expected {
        decision: PLUGIN_DECISION_PASS,
        value_ref: "175fb6999811628f22ec8cae4090c3a2e57d96a1c0e790cac6e919d6ff5c720a",
        states: (PluginLifecycleState::Healthy, PluginLifecycleEvent::Upgrade, PluginLifecycleState::Upgraded),
        side_effect: "upgrade-cutover",
        diagnostics: "",
    });
}

fn diagnostics_of(input: &PluginLifecycleStateInput<'_>) -> (String, Vec<String>) {
    let decision = evaluate_plugin_lifecycle_state(input).expect("evaluate");
    (decision.decision, decision.diagnostics)
}

#[test]
fn stale_manifest_receipts_deny_use() {
    let trace = trace();
    let stale = r("stale-manifest");
    let call = PluginHostcallReceipt {
        manifest_ref: stale.clone(),
        ..trace.call.clone()
    };
    let input = PluginLifecycleStateInput {
        hostcall: Some(&call),
        removal: None,
        upgrade: None,
        ..trace.input(Kind::HostcallRequest)
    };
    let (decision, diagnostics) = diagnostics_of(&input);
    assert_eq!(decision, PLUGIN_DECISION_DENY);
    assert!(diagnostics.iter().any(|diagnostic| diagnostic == "plugin lifecycle hostcall binding mismatch"));
    let health = PluginHealthReceipt {
        manifest_ref: stale.clone(),
        ..trace.health.clone()
    };
    let input = PluginLifecycleStateInput {
        health: Some(&health),
        removal: None,
        ..trace.input(Kind::UpgradeRequest)
    };
    let (decision, diagnostics) = diagnostics_of(&input);
    assert_eq!(decision, PLUGIN_DECISION_DENY);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "plugin lifecycle failed health blocks further use")
    );
    let removal = PluginRemovalReceipt {
        manifest_ref: stale,
        ..trace.removal.clone()
    };
    let input = PluginLifecycleStateInput {
        removal: Some(&removal),
        hostcall: None,
        upgrade: None,
        ..trace.input(Kind::RemovalRequest)
    };
    let (decision, diagnostics) = diagnostics_of(&input);
    assert_eq!(decision, PLUGIN_DECISION_DENY);
    assert!(diagnostics.iter().any(|diagnostic| diagnostic == "plugin lifecycle removal binding mismatch"));
}

#[test]
fn failed_health_blocks_swap_and_incomplete_cleanup_blocks_removal() {
    let trace = trace();
    let failed = parse_plugin_health_receipt(&health_value(&trace.manifest_value, HealthSpec {
        start_ref: &trace.start.receipt_ref,
        status: "failed",
    }))
    .expect("failed health");
    let input = PluginLifecycleStateInput {
        health: Some(&failed),
        removal: None,
        ..trace.input(Kind::UpgradeRequest)
    };
    let decision = evaluate_plugin_lifecycle_state(&input).expect("swap");
    assert_eq!(
        (decision.decision.as_str(), decision.prior_state),
        (PLUGIN_DECISION_DENY, PluginLifecycleState::Degraded)
    );
    assert!(!decision.side_effect_authorized);
    assert!(
        decision
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "plugin lifecycle failed health blocks further use")
    );
    let incomplete = removal_value(&trace.manifest_value, &trace.start.receipt_ref, &[]);
    let incomplete = parse_plugin_removal_receipt(&incomplete).expect("incomplete removal");
    let input = PluginLifecycleStateInput {
        removal: Some(&incomplete),
        hostcall: None,
        upgrade: None,
        ..trace.input(Kind::RemovalRequest)
    };
    let decision = evaluate_plugin_lifecycle_state(&input).expect("removal");
    assert_eq!(decision.decision, PLUGIN_DECISION_DENY);
    assert_eq!(decision.next_state, decision.prior_state);
    assert!(
        decision
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "plugin lifecycle removal cleanup incomplete")
    );
}

#[test]
fn bound_contracts_require_negotiation_before_activation() {
    let production = contract(true, ContractSpec {
        version: "1.0.0",
        operation: "storage.read",
    });
    let manifest = parsed(&bound_manifest(&production));
    let install = parse_plugin_install_receipt(&install_value(&manifest, true)).expect("install");
    let input = PluginLifecycleStateInput {
        evaluation_kind: Kind::ActivationRequest,
        manifest: &manifest,
        install: Some(&install),
        permission: None,
        activation: None,
        hostcall: None,
        health: None,
        removal: None,
        upgrade: None,
        negotiation: None,
        compatibility: None,
        recovery_receipt_ref: None,
    };
    let (decision, diagnostics) = diagnostics_of(&input);
    assert_eq!(decision, PLUGIN_DECISION_DENY);
    let expected = "plugin lifecycle extension negotiation receipt missing";
    assert!(diagnostics.iter().any(|diagnostic| diagnostic == expected));
}
