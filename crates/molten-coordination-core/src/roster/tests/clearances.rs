//! Production admission of the live Raft engine: registered and policy-gated, denied without an
//! environment policy or on any startup source binding but the one the policy names, and admitted
//! by a synthetic policy only inside this pure core.

use super::warrants::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

fn diagnostics(decision: &ConsensusEngineProductionAdmissionDecision) -> String {
    assert_eq!(decision.decision, ENGINE_DECISION_DENY, "{:?}", decision.diagnostics);
    decision.diagnostics.join(";")
}

#[test]
fn live_raft_is_registered_policy_gated_and_denied_without_a_policy() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    assert_eq!(descriptor.profile_id, CONSENSUS_PROFILE_RAFT);
    assert_eq!(descriptor.implementation_id, LIVE_RAFT_IMPLEMENTATION_ID);
    assert_eq!(descriptor.production_admission_status, PRODUCTION_STATUS_POLICY_GATED);
    assert_eq!(live_raft_engine_descriptor().expect("live descriptor"), descriptor);

    let registry = default_consensus_engine_registry().expect("engine registry");
    let production = admit_consensus_engine(&registry, &ConsensusEngineAdmissionInput {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: CONSENSUS_PROFILE_VERSION_LIVE_RAFT.to_owned(),
        requested_environment: CONSENSUS_ENVIRONMENT_PRODUCTION.to_owned(),
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LINEARIZABLE.to_owned(),
        required_capabilities: vec![ENGINE_CAPABILITY_PROPOSAL.to_owned()],
    })
    .expect("registry admission");
    assert_eq!(production.decision, ENGINE_DECISION_DENY);
    assert!(production.diagnostics.join(";").contains("not admitted for production runtime"));

    let denied = decide(&descriptor, None, None);
    let text = diagnostics(&denied);
    assert!(text.contains("no environment-scoped production policy"), "{text}");
    assert!(!denied.is_admitted());
    assert_eq!(denied.policy_ref, None);
    assert_eq!(denied.source_binding_ref, None);
    assert_eq!(decide(&descriptor, None, None).receipt_ref, denied.receipt_ref);
    let binding = source_binding();
    let unpolicied = decide(&descriptor, None, Some(&binding));
    assert!(!unpolicied.is_admitted(), "a source binding without a policy admits nothing");
}

#[test]
fn a_policy_admits_only_its_exact_environment_on_its_source_binding() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    // r[verify molten.fabric_consistency.production_admission_source_binding]
    let descriptor = live_descriptor();
    let policy = policy(&live_policy_fields());
    let binding = source_binding();
    let admitted = decide(&descriptor, Some(&policy), Some(&binding));
    assert!(admitted.is_admitted(), "{:?}", admitted.diagnostics);
    assert!(admitted.diagnostics.is_empty());
    assert_eq!(admitted.policy_ref.as_deref(), Some(policy.policy_ref.as_str()));
    assert_eq!(admitted.source_binding_ref.as_deref(), Some(binding.as_str()));
    assert_eq!(admitted.environment, ENVIRONMENT);
    assert_eq!(decide(&descriptor, Some(&policy), Some(&binding)), admitted, "the decision is deterministic");

    let elsewhere = decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: "another-environment",
        policy: Some(&policy),
        source_binding_ref: Some(&binding),
    })
    .expect("other environment");
    assert!(diagnostics(&elsewhere).contains("scoped to environment"));
}

#[test]
fn a_different_or_missing_source_binding_denies_with_both_bindings_named() {
    // r[verify molten.fabric_consistency.production_admission_source_binding]
    let descriptor = live_descriptor();
    let policy = policy(&live_policy_fields());
    let upgraded = upgraded_source_binding();
    let denied = decide(&descriptor, Some(&policy), Some(&upgraded));
    let text = diagnostics(&denied);
    let expected = format!(
        "production policy synthetic-lan-policy admits startup source binding {}, not this node's {upgraded}",
        source_binding()
    );
    assert_eq!(text, expected);
    assert_eq!(denied.source_binding_ref.as_deref(), Some(upgraded.as_str()));
    let admitted = decide(&descriptor, Some(&policy), Some(&source_binding()));
    assert_ne!(denied.receipt_ref, admitted.receipt_ref, "the receipt binds the deciding runtime");

    let unpresented = diagnostics(&decide(&descriptor, Some(&policy), None));
    assert!(unpresented.contains("no startup source binding was presented"), "{unpresented}");
}

#[test]
fn a_policy_matching_exactly_for_the_reserved_production_scope_still_denies() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    let policy = policy(&PolicyFields {
        environment: CONSENSUS_ENVIRONMENT_PRODUCTION,
        ..live_policy_fields()
    });
    let binding = source_binding();
    let decision = decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: CONSENSUS_ENVIRONMENT_PRODUCTION,
        policy: Some(&policy),
        source_binding_ref: Some(&binding),
    })
    .expect("reserved scope decision");
    assert_eq!(
        diagnostics(&decision),
        "production admission is never decided for the reserved \"production\" scope, only for a declared environment"
    );
}

#[test]
fn policies_for_another_engine_or_without_full_evidence_deny() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    let binding = source_binding();
    let model = default_raft_engine_descriptor().expect("model descriptor");
    let model_policy = policy(&PolicyFields {
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT,
        implementation_id: &model.implementation_id,
        ..live_policy_fields()
    });
    let text = diagnostics(&decide(&model, Some(&model_policy), Some(&binding)));
    assert!(text.contains("cannot be production-admitted by policy"), "{text}");
    let text = diagnostics(&decide(&descriptor, Some(&model_policy), Some(&binding)));
    assert!(text.contains("not the exact engine"), "{text}");

    let partial = policy(&PolicyFields {
        classes: &PRODUCTION_EVIDENCE_CLASSES[1..],
        ..live_policy_fields()
    });
    let text = diagnostics(&decide(&descriptor, Some(&partial), Some(&binding)));
    assert!(text.contains("binds no accepted separate-process-identity evidence"), "{text}");

    let model_environment = decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: CONSENSUS_ENVIRONMENT_MODEL,
        policy: None,
        source_binding_ref: Some(&binding),
    })
    .expect("model environment");
    assert!(diagnostics(&model_environment).contains("requires a declared environment"));
}

#[test]
fn malformed_policies_are_refused_at_parse() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    // r[verify molten.fabric_consistency.production_admission_source_binding]
    let unknown_class = policy_value(&PolicyFields {
        classes: &["separate-process-identity", "vibes"],
        ..live_policy_fields()
    });
    assert!(parse_consensus_engine_production_policy(&unknown_class).is_err());
    let repeated = policy_value(&PolicyFields {
        classes: &["commit", "commit"],
        ..live_policy_fields()
    });
    assert!(parse_consensus_engine_production_policy(&repeated).is_err());

    let source_binding_column = 7;
    let mut missing = policy_columns(&live_policy_fields());
    missing.remove(source_binding_column);
    let error = parse_consensus_engine_production_policy(&policy_record(missing)).expect_err("no source binding");
    assert!(format!("{error:?}").contains("consensus-engine-production-policy-v2"), "{error:?}");
    let not_a_ref = policy_value(&PolicyFields {
        source_binding_ref: "binding.json".to_owned(),
        ..live_policy_fields()
    });
    assert!(parse_consensus_engine_production_policy(&not_a_ref).is_err());
    let mut renamed = policy_columns(&live_policy_fields());
    renamed[source_binding_column] =
        molten_preserves_core::build::record("approval-window", vec![molten_preserves_core::build::u64_value(1)]);
    assert!(parse_consensus_engine_production_policy(&policy_record(renamed)).is_err());
    let mut first_schema = policy_columns(&live_policy_fields());
    first_schema[0] = molten_preserves_core::build::string("molten.consensus.engine-production-policy.v1");
    assert!(parse_consensus_engine_production_policy(&policy_record(first_schema)).is_err());
}

#[test]
fn a_policy_without_single_member_disk_loss_evidence_is_denied() {
    // r[verify molten.fabric_consistency.production_disk_loss_evidence]
    let (descriptor, binding) = (live_descriptor(), source_binding());
    let class = "single-member-disk-loss";
    let others: Vec<&str> = PRODUCTION_EVIDENCE_CLASSES.iter().copied().filter(|other| *other != class).collect();
    let without = policy(&PolicyFields {
        classes: &others,
        ..live_policy_fields()
    });
    let text = diagnostics(&decide(&descriptor, Some(&without), Some(&binding)));
    assert_eq!(text, "production policy synthetic-lan-policy binds no accepted single-member-disk-loss evidence");
    let only = policy_value(&PolicyFields {
        classes: &[class],
        ..live_policy_fields()
    });
    let parsed = parse_consensus_engine_production_policy(&only).expect("the class parses");
    assert_eq!(parsed.evidence.get(class), Some(&evidence_ref(class)));
    let complete = policy(&live_policy_fields());
    assert!(decide(&descriptor, Some(&complete), Some(&binding)).is_admitted());
}

#[hegel::test(test_cases = 32)]
fn hegel_a_policy_admits_exactly_its_own_source_binding(tc: hegel::TestCase) {
    // r[verify molten.fabric_consistency.production_admission_source_binding]
    let bound = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(7));
    let running = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(7));
    let binding = |index: u8| super::support::test_ref(&format!("startup-source-binding-{index}"));
    let descriptor = live_descriptor();
    let policy = policy(&PolicyFields {
        source_binding_ref: binding(bound),
        ..live_policy_fields()
    });
    let decision = decide(&descriptor, Some(&policy), Some(&binding(running)));
    assert_eq!(decision.is_admitted(), bound == running, "{:?}", decision.diagnostics);
}
