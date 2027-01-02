//! Canonical Preserves BLAKE3 digests for [`super::super::LiveRosterSource`].

/// Inputs for computing a canonical epoch digest over a Raft-committed membership epoch.
#[derive(Debug, Clone, Copy)]
pub struct EpochDigestInput<'a> {
    pub membership_epoch: u64,
    pub placement_epoch: u64,
    pub raft_term: u64,
    pub raft_log_index: u64,
    pub raft_commit_receipt_ref: &'a str,
    pub member_ids: &'a [String],
}

pub(super) struct ProbeTagFields<'a> {
    pub(super) sender_node_id: &'a str,
    pub(super) cluster_scope: &'a str,
    pub(super) membership_epoch_hint: u64,
    pub(super) observed_at_ticks: u64,
    pub(super) kind: &'a super::super::types::PeerProbeKind,
    pub(super) credential_ref: &'a str,
}

/// Inputs for computing a canonical proposal digest over a Raft epoch transition proposal.
#[derive(Debug, Clone, Copy)]
pub struct ProposalHashInput<'a> {
    pub base_membership_epoch: u64,
    pub target_membership_epoch: u64,
    pub target_placement_epoch: u64,
    pub observed_at_ticks: u64,
    pub kind: &'a super::super::types::EpochTransitionKind,
}

pub(in super::super) struct LivenessTickInput<'a> {
    pub node_id: &'a str,
    pub now_ticks: u64,
    pub silence_ticks: u64,
}

pub(in super::super) fn canonical_tick_event_ref(
    input: LivenessTickInput<'_>,
) -> Result<String, super::super::types::LiveMeshError> {
    let val = molten_preserves_shell::record("live-mesh-liveness-tick-v1", vec![
        molten_preserves_shell::string(input.node_id),
        molten_preserves_shell::u64_value(input.now_ticks),
        molten_preserves_shell::u64_value(input.silence_ticks),
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| {
        super::super::types::LiveMeshError::InvalidLivenessConfig {
            reason: format!("hash liveness tick: {err}"),
        }
    })
}

/// Canonical digest for a Raft epoch transition proposal.
pub fn canonical_proposal_digest(input: ProposalHashInput<'_>) -> Result<String, super::super::types::LiveMeshError> {
    let kind_val = match input.kind {
        super::super::types::EpochTransitionKind::MarkUnavailable {
            subject_node_id,
            supporting_event_refs,
        } => molten_preserves_shell::record("mark-unavailable", vec![
            molten_preserves_shell::string(subject_node_id),
            molten_preserves_shell::sequence(
                supporting_event_refs.iter().map(molten_preserves_shell::string).collect(),
            ),
        ]),
        super::super::types::EpochTransitionKind::MarkRecovered {
            subject_node_id,
            supporting_event_refs,
        } => molten_preserves_shell::record("mark-recovered", vec![
            molten_preserves_shell::string(subject_node_id),
            molten_preserves_shell::sequence(
                supporting_event_refs.iter().map(molten_preserves_shell::string).collect(),
            ),
        ]),
        super::super::types::EpochTransitionKind::AdmitJoin {
            descriptor,
            eligibility_ref,
        } => molten_preserves_shell::record("admit-join", vec![
            molten_preserves_shell::string(&descriptor.node_id),
            molten_preserves_shell::string(&descriptor.descriptor_ref),
            molten_preserves_shell::string(eligibility_ref),
        ]),
        super::super::types::EpochTransitionKind::MarkDraining {
            subject_node_id,
            supporting_event_refs,
        } => molten_preserves_shell::record("mark-draining", vec![
            molten_preserves_shell::string(subject_node_id),
            molten_preserves_shell::sequence(
                supporting_event_refs.iter().map(molten_preserves_shell::string).collect(),
            ),
        ]),
    };
    let val = molten_preserves_shell::record("live-mesh-epoch-proposal-v1", vec![
        molten_preserves_shell::u64_value(input.base_membership_epoch),
        molten_preserves_shell::u64_value(input.target_membership_epoch),
        molten_preserves_shell::u64_value(input.target_placement_epoch),
        molten_preserves_shell::u64_value(input.observed_at_ticks),
        kind_val,
    ]);
    let digest = molten_preserves_shell::canonical_hash(&val).map_err(|err| {
        super::super::types::LiveMeshError::InvalidCommitProof {
            reason: format!("hash proposal: {err}"),
        }
    })?;
    debug_assert!(is_valid_blake3_ref(&digest));
    debug_assert!(input.target_membership_epoch >= input.base_membership_epoch);
    Ok(digest)
}

/// Canonical digest binding one Raft-committed `(membership_epoch, placement_epoch, term, index)`.
pub fn canonical_epoch_digest(input: &EpochDigestInput<'_>) -> Result<String, super::super::types::LiveMeshError> {
    let val = molten_preserves_shell::record("live-mesh-authoritative-epoch-v1", vec![
        molten_preserves_shell::u64_value(input.membership_epoch),
        molten_preserves_shell::u64_value(input.placement_epoch),
        molten_preserves_shell::u64_value(input.raft_term),
        molten_preserves_shell::u64_value(input.raft_log_index),
        molten_preserves_shell::string(input.raft_commit_receipt_ref),
        molten_preserves_shell::sequence(input.member_ids.iter().map(molten_preserves_shell::string).collect()),
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| super::super::types::LiveMeshError::InvalidCommitProof {
        reason: format!("hash epoch: {err}"),
    })
}

pub(crate) fn is_valid_blake3_ref(value: &str) -> bool {
    value
        .strip_prefix("blake3:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub(super) fn canonical_probe_event_ref(
    probe: &super::super::types::SignedPeerProbe,
) -> Result<String, super::super::types::LiveMeshError> {
    let val = molten_preserves_shell::record("live-mesh-probe-event-v1", vec![
        molten_preserves_shell::string(&probe.sender_node_id),
        molten_preserves_shell::string(&probe.cluster_scope),
        molten_preserves_shell::u64_value(probe.observed_at_ticks),
        molten_preserves_shell::string(probe.kind.label()),
        molten_preserves_shell::string(&probe.auth_tag),
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| {
        super::super::types::LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: format!("hash probe event: {err}"),
        }
    })
}

pub(super) fn compute_probe_auth_tag(
    shared_secret: &str,
    fields: &ProbeTagFields<'_>,
) -> Result<String, super::super::types::LiveMeshError> {
    let kind_detail = match fields.kind {
        super::super::types::PeerProbeKind::Heartbeat => molten_preserves_shell::string("heartbeat"),
        super::super::types::PeerProbeKind::DrainIntent => molten_preserves_shell::string("drain-intent"),
        super::super::types::PeerProbeKind::JoinIntent { descriptor } => {
            molten_preserves_shell::record("join-intent", vec![
                molten_preserves_shell::string(&descriptor.node_id),
                molten_preserves_shell::string(&descriptor.descriptor_ref),
            ])
        }
        super::super::types::PeerProbeKind::SuspectPeer { target_node_id } => {
            molten_preserves_shell::record("suspect-peer", vec![molten_preserves_shell::string(target_node_id)])
        }
    };
    let val = molten_preserves_shell::record("live-mesh-probe-mac-v1", vec![
        molten_preserves_shell::string(shared_secret),
        molten_preserves_shell::string(fields.sender_node_id),
        molten_preserves_shell::string(fields.cluster_scope),
        molten_preserves_shell::u64_value(fields.membership_epoch_hint),
        molten_preserves_shell::u64_value(fields.observed_at_ticks),
        molten_preserves_shell::string(fields.credential_ref),
        kind_detail,
    ]);
    let tag = molten_preserves_shell::canonical_hash(&val).map_err(|err| {
        super::super::types::LiveMeshError::UnauthenticatedProbe {
            sender_node_id: fields.sender_node_id.to_owned(),
            reason: format!("compute probe mac: {err}"),
        }
    })?;
    debug_assert!(is_valid_blake3_ref(&tag));
    debug_assert!(!shared_secret.is_empty());
    Ok(tag)
}
