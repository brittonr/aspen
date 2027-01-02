//! Authenticated peer probe verification and canonical Preserves BLAKE3 digests for
//! [`super::LiveRosterSource`].
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

#[path = "auth/digests.rs"]
pub(super) mod digests;

pub use self::digests::EpochDigestInput;
pub use self::digests::ProposalHashInput;
pub use self::digests::canonical_epoch_digest;
pub use self::digests::canonical_proposal_digest;

pub(super) fn is_valid_blake3_ref(value: &str) -> bool {
    digests::is_valid_blake3_ref(value)
}

/// Registry of active peer probe credentials and revoked peers for one cluster scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerProbeAuthRegistry {
    cluster_scope: String,
    peer_secrets: std::collections::BTreeMap<String, (String, String)>,
    revoked_peers: std::collections::BTreeSet<String>,
}

impl PeerProbeAuthRegistry {
    #[must_use]
    pub fn new(cluster_scope: impl Into<String>) -> Self {
        Self {
            cluster_scope: cluster_scope.into(),
            peer_secrets: std::collections::BTreeMap::new(),
            revoked_peers: std::collections::BTreeSet::new(),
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
    ) -> Result<(), super::types::LiveMeshError> {
        let node_id = node_id.into();
        let credential_ref = credential_ref.into();
        let shared_secret = shared_secret.into();
        if node_id.trim().is_empty() || shared_secret.len() < 16 || !is_valid_blake3_ref(&credential_ref) {
            return Err(super::types::LiveMeshError::UnauthenticatedProbe {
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

    pub(super) fn lookup_active(&self, node_id: &str) -> Result<(&str, &str), super::types::LiveMeshError> {
        if self.revoked_peers.contains(node_id) {
            return Err(super::types::LiveMeshError::RevokedPeer {
                sender_node_id: node_id.to_owned(),
            });
        }
        self.peer_secrets
            .get(node_id)
            .map(|(cred, secret)| (cred.as_str(), secret.as_str()))
            .ok_or_else(|| super::types::LiveMeshError::UnauthenticatedProbe {
                sender_node_id: node_id.to_owned(),
                reason: "peer is not registered in the authenticated probe registry".to_owned(),
            })
    }
}

/// Inputs for signing a deterministic [`super::types::SignedPeerProbe`].
#[derive(Debug, Clone)]
pub struct PeerProbeSignRequest<'a> {
    pub sender_node_id: String,
    pub cluster_scope: String,
    pub membership_epoch_hint: u64,
    pub observed_at_ticks: u64,
    pub kind: super::types::PeerProbeKind,
    pub credential_ref: String,
    pub shared_secret: &'a str,
}

/// Sign a peer probe deterministically using canonical packed Preserves BLAKE3 over
/// `(secret, cluster_scope, sender_node_id, credential_ref, epoch_hint, observed_at_ticks, kind)`.
pub fn sign_peer_probe(
    request: PeerProbeSignRequest<'_>,
) -> Result<super::types::SignedPeerProbe, super::types::LiveMeshError> {
    let PeerProbeSignRequest {
        sender_node_id,
        cluster_scope,
        membership_epoch_hint,
        observed_at_ticks,
        kind,
        credential_ref,
        shared_secret,
    } = request;
    let auth_tag = digests::compute_probe_auth_tag(shared_secret, &digests::ProbeTagFields {
        sender_node_id: &sender_node_id,
        cluster_scope: &cluster_scope,
        membership_epoch_hint,
        observed_at_ticks,
        kind: &kind,
        credential_ref: &credential_ref,
    })?;
    debug_assert!(is_valid_blake3_ref(&auth_tag));
    debug_assert!(!sender_node_id.is_empty());
    Ok(super::types::SignedPeerProbe {
        sender_node_id,
        cluster_scope,
        membership_epoch_hint,
        observed_at_ticks,
        kind,
        credential_ref,
        auth_tag,
    })
}

/// Verify an inbound [`super::types::SignedPeerProbe`] fail-closed against `registry`, returning
/// its canonical event digest reference (`blake3:<64-hex>`).
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
pub fn verify_peer_probe(
    registry: &PeerProbeAuthRegistry,
    probe: &super::types::SignedPeerProbe,
) -> Result<String, super::types::LiveMeshError> {
    if probe.cluster_scope != registry.cluster_scope() {
        return Err(super::types::LiveMeshError::ScopeMismatch {
            expected: registry.cluster_scope().to_owned(),
            actual: probe.cluster_scope.clone(),
        });
    }
    let (expected_cred, secret) = registry.lookup_active(&probe.sender_node_id)?;
    if probe.credential_ref != expected_cred {
        return Err(super::types::LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: "probe credential_ref does not match registered peer credential".to_owned(),
        });
    }
    if !is_valid_blake3_ref(&probe.auth_tag) {
        return Err(super::types::LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: "probe auth_tag is not a valid blake3 digest".to_owned(),
        });
    }
    let expected_tag = digests::compute_probe_auth_tag(secret, &digests::ProbeTagFields {
        sender_node_id: &probe.sender_node_id,
        cluster_scope: &probe.cluster_scope,
        membership_epoch_hint: probe.membership_epoch_hint,
        observed_at_ticks: probe.observed_at_ticks,
        kind: &probe.kind,
        credential_ref: &probe.credential_ref,
    })?;
    if expected_tag != probe.auth_tag {
        return Err(super::types::LiveMeshError::UnauthenticatedProbe {
            sender_node_id: probe.sender_node_id.clone(),
            reason: "probe auth_tag verification failed".to_owned(),
        });
    }
    debug_assert_eq!(probe.cluster_scope, registry.cluster_scope());
    debug_assert_eq!(expected_tag, probe.auth_tag);
    digests::canonical_probe_event_ref(probe)
}
