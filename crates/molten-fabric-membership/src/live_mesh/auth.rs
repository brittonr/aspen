//! Authenticated peer probe verification and canonical Preserves BLAKE3 digests for
//! [`super::MeshMembershipProvider`].
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use super::types::EpochTransitionKind;
use super::types::LiveMeshError;
use super::types::PeerProbeKind;
use super::types::SignedPeerProbe;

/// Registry of active peer probe credentials and revoked peers for one cluster scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerProbeAuthRegistry {
    cluster_scope: String,
    peer_secrets: BTreeMap<String, (String, String)>,
    revoked_peers: BTreeSet<String>,
}

impl PeerProbeAuthRegistry {
    #[must_use]
    pub fn new(cluster_scope: impl Into<String>) -> Self {
        Self {
            cluster_scope: cluster_scope.into(),
            peer_secrets: BTreeMap::new(),
            revoked_peers: BTreeSet::new(),
        }
    }

    #[must_use]
    pub fn cluster_scope(&self) -> &str {
        &self.cluster_scope
    }

    /// Admit an authenticated peer with its `(credential_ref, shared_secret)` binding.
    pub fn register_peer(
        &mut self,
        node_id: impl Into<String>,
        credential_ref: impl Into<String>,
        shared_secret: impl Into<String>,
    ) -> Result<(), LiveMeshError> {
        let node_id = node_id.into();
        let credential_ref = credential_ref.into();
        let shared_secret = shared_secret.into();
        if node_id.trim().is_empty() || shared_secret.len() < 16 || !is_valid_blake3_ref(&credential_ref) {
            return Err(LiveMeshError::UnauthenticatedProbe {
                sender_node_id: node_id,
                reason:
                    "peer registration requires non-empty node_id, valid blake3 credential_ref, and >=16-byte secret"
                        .to_owned(),
            });
        }
        self.revoked_peers.remove(&node_id);
        self.peer_secrets.insert(node_id, (credential_ref, shared_secret));
        Ok(())
    }

    /// Permanently revoke `node_id` so all subsequent probes from it fail closed.
    pub fn revoke_peer(&mut self, node_id: &str) {
        self.peer_secrets.remove(node_id);
        self.revoked_peers.insert(node_id.to_owned());
    }

    #[must_use]
    pub fn is_revoked(&self, node_id: &str) -> bool {
        self.revoked_peers.contains(node_id)
    }

    pub(super) fn lookup_active(&self, node_id: &str) -> Result<(&str, &str), LiveMeshError> {
        if self.revoked_peers.contains(node_id) {
            return Err(LiveMeshError::RevokedPeer {
                sender_node_id: node_id.to_owned(),
            });
        }
        self.peer_secrets
            .get(node_id)
            .map(|(cred, secret)| (cred.as_str(), secret.as_str()))
            .ok_or_else(|| LiveMeshError::UnauthenticatedProbe {
                sender_node_id: node_id.to_owned(),
                reason: "peer is not registered in the authenticated probe registry".to_owned(),
            })
    }
}

/// Sign a peer probe deterministically using canonical packed Preserves BLAKE3 over
/// `(secret, cluster_scope, sender_node_id, credential_ref, epoch_hint, observed_at_ticks, kind)`.
pub fn sign_peer_probe(
    sender_node_id: impl Into<String>,
    cluster_scope: impl Into<String>,
    membership_epoch_hint: u64,
    observed_at_ticks: u64,
    kind: PeerProbeKind,
    credential_ref: impl Into<String>,
    shared_secret: &str,
) -> Result<SignedPeerProbe, LiveMeshError> {
    let sender_node_id = sender_node_id.into();
    let cluster_scope = cluster_scope.into();
    let credential_ref = credential_ref.into();
    let auth_tag = compute_probe_auth_tag(
        shared_secret,
        &sender_node_id,
        &cluster_scope,
        membership_epoch_hint,
        observed_at_ticks,
        &kind,
        &credential_ref,
    )?;
    Ok(SignedPeerProbe {
        sender_node_id,
        cluster_scope,
        membership_epoch_hint,
        observed_at_ticks,
        kind,
        credential_ref,
        auth_tag,
    })
}

/// Verify an inbound [`SignedPeerProbe`] fail-closed against `registry`, returning its canonical
/// event digest reference (`blake3:<64-hex>`).
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn verify_peer_probe(registry: &PeerProbeAuthRegistry, probe: &SignedPeerProbe) -> Result<String, LiveMeshError> {
    if probe.cluster_scope != registry.cluster_scope() {
        return Err(LiveMeshError::ScopeMismatch {
            expected: registry.cluster_scope().to_owned(),
            actual: probe.cluster_scope.clone(),
        });
    }
    let (expected_cred, secret) = registry.lookup_active(&probe.sender_node_id)?;
    if probe.credential_ref != expected_cred {
        return Err(LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: "probe credential_ref does not match registered peer credential".to_owned(),
        });
    }
    if !is_valid_blake3_ref(&probe.auth_tag) {
        return Err(LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: "probe auth_tag is not a valid blake3 digest".to_owned(),
        });
    }
    let expected_tag = compute_probe_auth_tag(
        secret,
        &probe.sender_node_id,
        &probe.cluster_scope,
        probe.membership_epoch_hint,
        probe.observed_at_ticks,
        &probe.kind,
        &probe.credential_ref,
    )?;
    if expected_tag != probe.auth_tag {
        return Err(LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: "probe auth_tag verification failed".to_owned(),
        });
    }
    canonical_probe_event_ref(probe)
}

/// Canonical digest for a Raft epoch transition proposal.
pub fn canonical_proposal_digest(
    base_membership_epoch: u64,
    target_membership_epoch: u64,
    target_placement_epoch: u64,
    observed_at_ticks: u64,
    kind: &EpochTransitionKind,
) -> Result<String, LiveMeshError> {
    let kind_val = match kind {
        EpochTransitionKind::MarkUnavailable {
            subject_node_id,
            supporting_event_refs,
        } => molten_preserves_shell::record("mark-unavailable", vec![
            molten_preserves_shell::string(subject_node_id),
            molten_preserves_shell::sequence(
                supporting_event_refs.iter().map(molten_preserves_shell::string).collect(),
            ),
        ]),
        EpochTransitionKind::MarkRecovered {
            subject_node_id,
            supporting_event_refs,
        } => molten_preserves_shell::record("mark-recovered", vec![
            molten_preserves_shell::string(subject_node_id),
            molten_preserves_shell::sequence(
                supporting_event_refs.iter().map(molten_preserves_shell::string).collect(),
            ),
        ]),
        EpochTransitionKind::AdmitJoin {
            descriptor,
            eligibility_ref,
        } => molten_preserves_shell::record("admit-join", vec![
            molten_preserves_shell::string(&descriptor.node_id),
            molten_preserves_shell::string(&descriptor.descriptor_ref),
            molten_preserves_shell::string(eligibility_ref),
        ]),
        EpochTransitionKind::MarkDraining {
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
        molten_preserves_shell::u64_value(base_membership_epoch),
        molten_preserves_shell::u64_value(target_membership_epoch),
        molten_preserves_shell::u64_value(target_placement_epoch),
        molten_preserves_shell::u64_value(observed_at_ticks),
        kind_val,
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| LiveMeshError::InvalidCommitProof {
        reason: format!("hash proposal: {err}"),
    })
}

/// Canonical digest binding one Raft-committed `(membership_epoch, placement_epoch, term, index)`.
pub fn canonical_epoch_digest(
    membership_epoch: u64,
    placement_epoch: u64,
    raft_term: u64,
    raft_log_index: u64,
    raft_commit_receipt_ref: &str,
    member_ids: &[String],
) -> Result<String, LiveMeshError> {
    let val = molten_preserves_shell::record("live-mesh-authoritative-epoch-v1", vec![
        molten_preserves_shell::u64_value(membership_epoch),
        molten_preserves_shell::u64_value(placement_epoch),
        molten_preserves_shell::u64_value(raft_term),
        molten_preserves_shell::u64_value(raft_log_index),
        molten_preserves_shell::string(raft_commit_receipt_ref),
        molten_preserves_shell::sequence(member_ids.iter().map(molten_preserves_shell::string).collect()),
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| LiveMeshError::InvalidCommitProof {
        reason: format!("hash epoch: {err}"),
    })
}

pub(super) fn is_valid_blake3_ref(value: &str) -> bool {
    value
        .strip_prefix("blake3:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

fn canonical_probe_event_ref(probe: &SignedPeerProbe) -> Result<String, LiveMeshError> {
    let val = molten_preserves_shell::record("live-mesh-probe-event-v1", vec![
        molten_preserves_shell::string(&probe.sender_node_id),
        molten_preserves_shell::string(&probe.cluster_scope),
        molten_preserves_shell::u64_value(probe.observed_at_ticks),
        molten_preserves_shell::string(probe.kind.label()),
        molten_preserves_shell::string(&probe.auth_tag),
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| LiveMeshError::UnauthenticatedProbe {
        sender_node_id: probe.sender_node_id.clone(),
        reason: format!("hash probe event: {err}"),
    })
}

fn compute_probe_auth_tag(
    shared_secret: &str,
    sender_node_id: &str,
    cluster_scope: &str,
    membership_epoch_hint: u64,
    observed_at_ticks: u64,
    kind: &PeerProbeKind,
    credential_ref: &str,
) -> Result<String, LiveMeshError> {
    let kind_detail = match kind {
        PeerProbeKind::Heartbeat => molten_preserves_shell::string("heartbeat"),
        PeerProbeKind::DrainIntent => molten_preserves_shell::string("drain-intent"),
        PeerProbeKind::JoinIntent { descriptor } => molten_preserves_shell::record("join-intent", vec![
            molten_preserves_shell::string(&descriptor.node_id),
            molten_preserves_shell::string(&descriptor.descriptor_ref),
        ]),
        PeerProbeKind::SuspectPeer { target_node_id } => {
            molten_preserves_shell::record("suspect-peer", vec![molten_preserves_shell::string(target_node_id)])
        }
    };
    let val = molten_preserves_shell::record("live-mesh-probe-mac-v1", vec![
        molten_preserves_shell::string(shared_secret),
        molten_preserves_shell::string(sender_node_id),
        molten_preserves_shell::string(cluster_scope),
        molten_preserves_shell::u64_value(membership_epoch_hint),
        molten_preserves_shell::u64_value(observed_at_ticks),
        molten_preserves_shell::string(credential_ref),
        kind_detail,
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| LiveMeshError::UnauthenticatedProbe {
        sender_node_id: sender_node_id.to_owned(),
        reason: format!("compute probe mac: {err}"),
    })
}
