//! The five-voter live Raft engine: its own policy-gated descriptor outside the default registry,
//! denied for production, and never admitted by the three-voter engine's policy or approval.

use super::warrants::*;
use crate::roster::*;

fn five_voter_descriptor() -> ConsensusEngineDescriptor {
    live_raft_five_voter_engine_descriptor().expect("five-voter descriptor")
}

#[test]
fn five_voter_engine_has_its_own_policy_gated_descriptor_outside_the_default_registry() {
    // r[verify molten.consensus.live_raft_static_voter_counts]
    let descriptor = five_voter_descriptor();
    assert_eq!(descriptor.profile_id, CONSENSUS_PROFILE_RAFT);
    assert_eq!(descriptor.profile_version, CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE);
    assert_eq!(descriptor.implementation_id, LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_ID);
    assert_eq!(descriptor.production_admission_status, PRODUCTION_STATUS_POLICY_GATED);
    assert!(descriptor.caveats.iter().any(|caveat| caveat == "five-static-voters"));
    assert_eq!(parse_consensus_engine_descriptor(&descriptor.value).expect("descriptor parses"), descriptor);
    assert_ne!(descriptor.descriptor_ref, live_descriptor().descriptor_ref);

    let registry = default_consensus_engine_registry().expect("engine registry");
    assert!(
        registry
            .entries
            .iter()
            .all(|entry| entry.profile_version != CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE)
    );
    let lookup = admit_consensus_engine(&registry, &ConsensusEngineAdmissionInput {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE.to_owned(),
        requested_environment: CONSENSUS_ENVIRONMENT_PRODUCTION.to_owned(),
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LINEARIZABLE.to_owned(),
        required_capabilities: vec![ENGINE_CAPABILITY_PROPOSAL.to_owned()],
    })
    .expect("registry admission");
    assert_eq!(lookup.decision, ENGINE_DECISION_DENY);

    let denied = decide(&descriptor, None, None, None);
    assert!(!denied.is_admitted());
    let text = denied.diagnostics.join(";");
    assert!(text.contains("no environment-scoped production policy admits live-raft-static-5-v1"), "{text}");
    assert!(text.contains("no operator approval receipt admits live-raft-static-5-v1"), "{text}");
}

#[test]
fn three_voter_policy_and_approval_never_admit_the_five_voter_engine() {
    // r[verify molten.consensus.live_raft_static_voter_counts]
    let three = live_descriptor();
    let five = five_voter_descriptor();
    let policy = policy(&live_policy_fields());
    let three_approval = approval(&matching_approval_fields(&policy, &three));
    assert!(decide(&three, Some(&policy), Some(&three_approval), Some(APPROVED_AT)).is_admitted());

    let mixed = decide(&five, Some(&policy), Some(&three_approval), Some(APPROVED_AT));
    assert!(!mixed.is_admitted());
    let text = mixed.diagnostics.join(";");
    assert!(text.contains("not the exact engine raft/live-raft-static-5-v1/live-raft-static-5-v1"), "{text}");
    assert!(text.contains("exact engine descriptor"), "{text}");

    let five_policy = policy_for_five();
    let five_approval = approval(&matching_approval_fields(&five_policy, &five));
    let reversed = decide(&three, Some(&five_policy), Some(&five_approval), Some(APPROVED_AT));
    assert!(!reversed.is_admitted());
    assert!(reversed.diagnostics.join(";").contains("not the exact engine raft/live-raft-static-v1"));
}

fn policy_for_five() -> ConsensusEngineProductionPolicy {
    policy(&PolicyFields {
        profile_version: CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE,
        implementation_id: LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_ID,
        ..live_policy_fields()
    })
}
