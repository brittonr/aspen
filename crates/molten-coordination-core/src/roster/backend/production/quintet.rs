//! The live replicated Raft engine bound to five static voters (`live-raft-static-5-v1`). It is a
//! profile of its own, policy-gated like the three-voter engine, and it stays outside
//! [`super::catalog::default_consensus_engine_registry`]: the default registry, its ref and the
//! production work bound to the three-voter engine are unchanged by it. Nothing in Aspen holds a
//! production policy for it.

/// The descriptor of `raft` / `live-raft-static-5-v1`. Its evidence refs name the five-process
/// loopback runs only.
// r[impl molten.consensus.live_raft_static_voter_counts]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn live_raft_five_voter_engine_descriptor() -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor>
{
    super::catalog::descriptor(&super::catalog::ConsensusEngineDescriptorInput {
        profile_id: crate::roster::CONSENSUS_PROFILE_RAFT,
        profile_version: crate::roster::CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE,
        implementation_id: crate::roster::LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_ID,
        enabled: true,
        supported_read_consistency_modes: &[
            crate::vocab::READ_CONSISTENCY_LINEARIZABLE,
            crate::vocab::READ_CONSISTENCY_LOCAL_STALE,
        ],
        capabilities: &[
            super::ENGINE_CAPABILITY_PROPOSAL,
            super::ENGINE_CAPABILITY_LINEARIZABLE_READ,
            super::ENGINE_CAPABILITY_LOCAL_STALE_READ,
            super::ENGINE_CAPABILITY_SNAPSHOT,
            super::ENGINE_CAPABILITY_RECOVERY,
            super::ENGINE_CAPABILITY_PLACEMENT_VALIDATION,
            super::ENGINE_CAPABILITY_READBACK_SUMMARY,
        ],
        currentness_evidence_classes: &["quorum-read-index"],
        membership_capabilities: &[super::MEMBERSHIP_CAPABILITY_DENY_UNSUPPORTED],
        production_admission_status: crate::roster::PRODUCTION_STATUS_POLICY_GATED,
        required_evidence_refs: vec![crate::roster::synthetic_ref("live-raft-loopback-five-process-evidence")],
        conformance_receipt_refs: Vec::new(),
        caveats: crate::roster::tuning::default_consensus_caveats()
            .into_iter()
            .chain(
                [
                    "static-membership-only",
                    "five-static-voters",
                    "loopback-distinct-process-evidence-only",
                    "production-requires-environment-policy-bound-to-startup-source-binding",
                ]
                .map(str::to_owned),
            )
            .collect(),
    })
}
