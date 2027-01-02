//! The live replicated Raft engine (`fabric_consistency::raft`) in the engine registry. Its status
//! is policy-gated: it stays denied for production until an environment-scoped policy admits it,
//! for that environment alone and on the startup source binding the policy names.

/// The registry descriptor of `raft` / `live-raft-static-v1`. Its evidence refs name the archived
/// loopback distinct-process runs; no engine conformance receipt exists for it yet.
// r[impl molten.fabric_consistency.production_admission_decision]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn live_raft_engine_descriptor() -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor> {
    super::catalog::descriptor(&super::catalog::ConsensusEngineDescriptorInput {
        profile_id: crate::roster::CONSENSUS_PROFILE_RAFT,
        profile_version: crate::roster::CONSENSUS_PROFILE_VERSION_LIVE_RAFT,
        implementation_id: crate::roster::LIVE_RAFT_IMPLEMENTATION_ID,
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
        required_evidence_refs: vec![
            crate::roster::synthetic_ref("live-raft-loopback-three-process-evidence"),
            crate::roster::synthetic_ref("live-raft-loopback-failover-evidence"),
        ],
        conformance_receipt_refs: Vec::new(),
        caveats: crate::roster::tuning::default_consensus_caveats()
            .into_iter()
            .chain(
                [
                    "static-membership-only",
                    "loopback-distinct-process-evidence-only",
                    "production-requires-environment-policy-bound-to-startup-source-binding",
                ]
                .map(str::to_owned),
            )
            .collect(),
    })
}
