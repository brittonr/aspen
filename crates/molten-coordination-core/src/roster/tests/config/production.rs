//! Production admission of the live Raft engine: registered and policy-gated, denied without an
//! environment policy and a matching, current operator approval, and admitted by a synthetic
//! approval only inside this pure core.

use super::warrants::*;
use crate::roster::*;

fn diagnostics(decision: &ConsensusEngineProductionAdmissionDecision) -> String {
    assert_eq!(decision.decision, ENGINE_DECISION_DENY, "{:?}", decision.diagnostics);
    decision.diagnostics.join(";")
}

#[test]
fn live_raft_is_registered_policy_gated_and_denied_without_policy_or_approval() {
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

    let denied = decide(&descriptor, None, None, None);
    let text = diagnostics(&denied);
    assert!(text.contains("no environment-scoped production policy"), "{text}");
    assert!(text.contains("no operator approval receipt"), "{text}");
    assert!(!denied.is_admitted());
    assert_eq!(denied.policy_ref, None);
    assert_eq!(denied.approval_ref, None);
    assert_eq!(decide(&descriptor, None, None, None).receipt_ref, denied.receipt_ref);
}

#[test]
fn synthetic_policy_and_approval_admit_only_their_exact_environment() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    let policy = policy(&live_policy_fields());
    let approval = approval(&matching_approval_fields(&policy, &descriptor));
    let admitted = decide(&descriptor, Some(&policy), Some(&approval), Some(APPROVED_AT));
    assert!(admitted.is_admitted(), "{:?}", admitted.diagnostics);
    assert!(admitted.diagnostics.is_empty());
    assert_eq!(admitted.policy_ref.as_deref(), Some(policy.policy_ref.as_str()));
    assert_eq!(admitted.approval_ref.as_deref(), Some(approval.approval_ref.as_str()));
    assert_eq!(admitted.environment, ENVIRONMENT);

    let elsewhere = decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: "another-environment",
        policy: Some(&policy),
        approval: Some(&approval),
        evaluated_at: Some(APPROVED_AT),
    })
    .expect("other environment");
    let text = diagnostics(&elsewhere);
    assert!(text.contains("scoped to environment"), "{text}");
    assert!(text.contains("does not match the requested environment"), "{text}");
}

#[test]
fn missing_mismatched_or_expired_approval_denies() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    let policy = policy(&live_policy_fields());
    let matching = || matching_approval_fields(&policy, &descriptor);
    let other_ref = super::support::test_ref("substituted");
    let mismatches = [
        (
            ApprovalFields {
                policy_ref: other_ref.clone(),
                ..matching()
            },
            "match the environment policy",
        ),
        (
            ApprovalFields {
                descriptor_ref: other_ref.clone(),
                ..matching()
            },
            "match the exact engine descriptor",
        ),
        (
            ApprovalFields {
                environment: "elsewhere".to_owned(),
                ..matching()
            },
            "match the requested environment",
        ),
        (
            ApprovalFields {
                failure_model_ref: other_ref.clone(),
                ..matching()
            },
            "match the policy failure model",
        ),
        (
            ApprovalFields {
                evidence_refs: vec![other_ref],
                ..matching()
            },
            "match the policy evidence refs",
        ),
        (
            ApprovalFields {
                expires_at: EXPIRES_AT + APPROVAL_WINDOW,
                ..matching()
            },
            "exceeds the policy bound",
        ),
    ];
    for (fields, expected) in &mismatches {
        let approval = approval(fields);
        let text = diagnostics(&decide(&descriptor, Some(&policy), Some(&approval), Some(APPROVED_AT)));
        assert!(text.contains(expected), "{expected}: {text}");
    }

    let approval = approval(&matching());
    let windows = [
        (None, "without an evaluation time"),
        (Some(APPROVED_AT - 1), "not valid before"),
        (Some(EXPIRES_AT), "expired"),
        (Some(u64::MAX), "expired"),
    ];
    for (evaluated_at, expected) in windows {
        let text = diagnostics(&decide(&descriptor, Some(&policy), Some(&approval), evaluated_at));
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let missing = diagnostics(&decide(&descriptor, Some(&policy), None, Some(APPROVED_AT)));
    assert!(missing.contains("no operator approval receipt"), "{missing}");
    let orphan = diagnostics(&decide(&descriptor, None, Some(&approval), Some(APPROVED_AT)));
    assert!(orphan.contains("without its environment policy"), "{orphan}");
}

#[test]
fn policies_for_another_engine_or_without_full_evidence_deny() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    let model = default_raft_engine_descriptor().expect("model descriptor");
    let model_policy = policy(&PolicyFields {
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT,
        implementation_id: &model.implementation_id,
        ..live_policy_fields()
    });
    let model_approval = approval(&matching_approval_fields(&model_policy, &model));
    let text = diagnostics(&decide(&model, Some(&model_policy), Some(&model_approval), Some(APPROVED_AT)));
    assert!(text.contains("cannot be production-admitted by policy"), "{text}");
    let text = diagnostics(&decide(&descriptor, Some(&model_policy), Some(&model_approval), Some(APPROVED_AT)));
    assert!(text.contains("not the exact engine"), "{text}");

    let partial = policy(&PolicyFields {
        classes: &PRODUCTION_EVIDENCE_CLASSES[1..],
        ..live_policy_fields()
    });
    let approval = approval(&matching_approval_fields(&partial, &descriptor));
    let text = diagnostics(&decide(&descriptor, Some(&partial), Some(&approval), Some(APPROVED_AT)));
    assert!(text.contains("binds no accepted separate-process-identity evidence"), "{text}");

    let model_environment = decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: CONSENSUS_ENVIRONMENT_MODEL,
        policy: None,
        approval: None,
        evaluated_at: None,
    })
    .expect("model environment");
    assert!(diagnostics(&model_environment).contains("requires a declared environment"));
}

#[test]
fn malformed_policies_and_approvals_are_refused_at_parse() {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let descriptor = live_descriptor();
    let policy = policy(&live_policy_fields());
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
    let zero_window = policy_value(&PolicyFields {
        approval_window: 0,
        ..live_policy_fields()
    });
    assert!(parse_consensus_engine_production_policy(&zero_window).is_err());

    let matching = || matching_approval_fields(&policy, &descriptor);
    let inverted = approval_value(&ApprovalFields {
        expires_at: APPROVED_AT,
        ..matching()
    });
    assert!(parse_consensus_engine_operator_approval(&inverted).is_err());
    let mut reversed = matching();
    reversed.evidence_refs.reverse();
    assert!(parse_consensus_engine_operator_approval(&approval_value(&reversed)).is_err());
    let empty = approval_value(&ApprovalFields {
        evidence_refs: Vec::new(),
        ..matching()
    });
    assert!(parse_consensus_engine_operator_approval(&empty).is_err());
    assert!(parse_consensus_engine_operator_approval(&policy.value).is_err());
}

#[hegel::test(test_cases = 32)]
fn hegel_approval_admits_exactly_inside_its_window(tc: hegel::TestCase) {
    // r[verify molten.fabric_consistency.production_admission_decision]
    let now = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(3 * EXPIRES_AT));
    let descriptor = live_descriptor();
    let policy = policy(&live_policy_fields());
    let approval = approval(&matching_approval_fields(&policy, &descriptor));
    let decision = decide(&descriptor, Some(&policy), Some(&approval), Some(now));
    assert_eq!(decision.is_admitted(), (APPROVED_AT..EXPIRES_AT).contains(&now));
}
