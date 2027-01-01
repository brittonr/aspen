use super::*;

pub(super) fn claim_context() -> WorldClaimAdmissionContext {
    let root = commit_ref("claim-root");
    let successor = commit_ref("claim-successor");
    WorldClaimAdmissionContext {
        current: Some(WorldHeadState {
            branch_id: branch(),
            branch_class: WorldBranchClass::Local,
            head: root.clone(),
            generation: CURRENT_GENERATION,
            policy_ref: claim_policy_ref(),
        }),
        history: vec![
            WorldCommitHistoryNode {
                commit: root.clone(),
                parents: Vec::new(),
            },
            WorldCommitHistoryNode {
                commit: successor,
                parents: vec![root],
            },
        ],
        policy: WorldHeadPolicy {
            policy_ref: claim_policy_ref(),
            allowed_branch_classes: std::collections::BTreeSet::from([WorldBranchClass::Local]),
            allowed_purposes: std::collections::BTreeSet::from([WorldHeadPurpose::Advance]),
            allowed_signer_roles: std::collections::BTreeSet::from([WorldHeadSignerRole::Maintainer]),
            signature_threshold: MINIMUM_REPLICAS,
            max_conflicts: MAX_WORLD_HEAD_CONFLICTS,
            allow_recovery: false,
            require_independent_recovery_currentness: false,
        },
        bounds: WorldHeadBounds::standard(),
        max_claims: MAX_WORLD_DISTRIBUTION_CLAIMS,
    }
}

pub(super) fn source_inventory(manifest: &Manifest, profile: &WorldReplicationProfile, source_peer: &str) -> Inventory {
    Inventory {
        replicas: manifest
            .contents
            .iter()
            .map(|content| Replica {
                content_ref: content.content_ref.clone(),
                peer_id: source_peer.to_string(),
                fault_domain: "source-domain".to_string(),
                generation: profile.generation,
                membership_epoch: profile.membership_epoch,
                placement_epoch: profile.placement_epoch,
                present: true,
                identity_verified: true,
                pinned: true,
                protected: true,
                manifest_ref: content.manifest_ref.clone(),
                cleanup_clearance_ref: None,
            })
            .collect(),
    }
}

pub(super) fn target_peer(profile: &WorldReplicationProfile) -> Peer {
    Peer {
        peer_id: reference("target-peer"),
        fault_domain: "target-domain".to_string(),
        membership_epoch: profile.membership_epoch,
        placement_epoch: profile.placement_epoch,
        available: true,
        capacity_bytes: MAX_WORLD_DISTRIBUTION_BYTES,
    }
}

pub(super) fn replication_profile() -> WorldReplicationProfile {
    WorldReplicationProfile {
        service_id: "world-distribution-shell-test".to_string(),
        generation: CURRENT_GENERATION,
        membership_epoch: CURRENT_GENERATION,
        placement_epoch: CURRENT_GENERATION,
        authority_ref: reference("replication-authority"),
        identity_ref: reference("replication-identity"),
        content_profile_ref: reference("content-profile"),
        transport_profile_ref: reference("transport-profile"),
        retention_policy_ref: reference("retention-policy"),
        evidence_profile_ref: reference("evidence-profile"),
        desired_replicas: DESIRED_REPLICAS,
        minimum_verified_replicas: MINIMUM_REPLICAS,
        minimum_fault_domains: MINIMUM_DOMAINS,
        max_attempts: MAX_ATTEMPTS,
        max_concurrent_transfers: TRANSFER_LIMIT,
        max_transfer_bytes: MAX_WORLD_DISTRIBUTION_BYTES,
        max_queue_depth: QUEUE_LIMIT,
        max_timers: TIMER_LIMIT,
    }
}

pub(super) fn sync_context() -> WorldSyncContext {
    WorldSyncContext {
        inventory: Vec::new(),
        progress: None,
        peers: Vec::new(),
        epoch_ref: DagEpochRef::new(reference("world-sync-epoch")).expect("epoch ref"),
        generation: CURRENT_GENERATION,
        policy_ref: DagPolicyRef::new(reference("world-sync-policy")).expect("policy ref"),
        strategy: DagSyncStrategy::Full,
        bounds: DagBounds {
            max_nodes: MAX_WORLD_DISTRIBUTION_OBJECTS,
            max_edges: MAX_DAG_EDGES,
            max_roots: MAX_DAG_ROOTS,
            max_depth: MAX_DAG_DEPTH,
            max_bytes: MAX_WORLD_DISTRIBUTION_BYTES,
            max_steps: MAX_WORLD_DISTRIBUTION_OBJECTS,
            max_peers: MAX_DAG_PEERS,
        },
    }
}

pub(super) fn complete_retention_classes() -> Vec<WorldRetentionClassObservation> {
    WorldRetentionClass::all()
        .into_iter()
        .map(|class| WorldRetentionClassObservation {
            class,
            owner_ref: reference(&format!("owner:{}", class.as_str())),
            roots: Vec::new(),
            observed: true,
            evidence_refs: vec![reference(&format!("evidence:{}", class.as_str()))],
        })
        .collect()
}

pub(super) fn world_bounds() -> WorldCommitBounds {
    WorldCommitBounds {
        max_parents: MAX_WORLD_COMMIT_PARENTS,
        max_roots: MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: MAX_WORLD_DISTRIBUTION_OBJECTS,
    }
}

pub(super) fn branch() -> WorldBranchId {
    WorldBranchId::new("main").expect("branch")
}

pub(super) fn claim_policy_ref() -> WorldHeadPolicyRef {
    WorldHeadPolicyRef::new(reference("claim-policy")).expect("claim policy ref")
}

pub(super) fn commit_ref(label: &str) -> WorldCommitRef {
    WorldCommitRef::new(reference(label)).expect("commit ref")
}

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) struct ClaimTransport {
    pub(super) carriers: Vec<WorldClaimCarrier>,
}

impl WorldClaimTransportPort for ClaimTransport {
    fn receive_claims(&mut self, _maximum: usize) -> crate::failures::Result<Vec<WorldClaimCarrier>> {
        Ok(self.carriers.clone())
    }
}

pub(super) struct ClaimAuthentication;

impl WorldClaimAuthenticationPort for ClaimAuthentication {
    fn authenticate_claim(
        &mut self,
        carrier: &WorldClaimCarrier,
    ) -> crate::failures::Result<WorldHeadAuthenticationObservation> {
        Ok(WorldHeadAuthenticationObservation {
            statement_ref: WorldHeadStatementRef::new(reference("claim-statement")).expect("statement ref"),
            decision_ref: WorldHeadAuthenticationDecisionRef::new(reference("claim-authentication"))
                .expect("authentication ref"),
            passed: true,
            purpose_matches: true,
            policy_matches: true,
            signers: vec![WorldHeadSignerObservation {
                key_identity_ref: reference("claim-key"),
                role: Some(WorldHeadSignerRole::Maintainer),
                authenticated: true,
                current: true,
                revoked: false,
                authority_admitted: carrier.claim.successor_generation == NEXT_GENERATION,
            }],
        })
    }
}

pub(super) struct ClaimAuthority {
    pub(super) admitted: bool,
}

impl WorldClaimAuthorityPort for ClaimAuthority {
    fn observe_claim_authority(
        &mut self,
        _carrier: &WorldClaimCarrier,
    ) -> crate::failures::Result<WorldClaimAuthorityFacts> {
        Ok(WorldClaimAuthorityFacts {
            authority: WorldHeadAuthorityObservation {
                authority_ref: WorldHeadAuthorityRef::new(reference("claim-authority")).expect("authority ref"),
                policy_ref: claim_policy_ref(),
                admitted: self.admitted,
                observed_generation: CURRENT_GENERATION,
            },
            currentness: WorldHeadCurrentnessObservation {
                durable_generation_observed: true,
                independent_ref: None,
            },
            evidence_ref: reference("claim-authority-evidence"),
        })
    }
}

pub(super) fn claim_carrier() -> WorldClaimCarrier {
    WorldClaimCarrier {
        peer_ref: reference("claim-peer"),
        claim_ref: WorldHeadClaimRef::new(reference("claim-ref")).expect("claim ref"),
        claim: WorldHeadClaim {
            branch_id: branch(),
            branch_class: WorldBranchClass::Local,
            expected_head: Some(commit_ref("claim-root")),
            successor_head: commit_ref("claim-successor"),
            expected_generation: CURRENT_GENERATION,
            successor_generation: NEXT_GENERATION,
            purpose: WorldHeadPurpose::Advance,
            policy_ref: claim_policy_ref(),
            source_heads: Vec::new(),
        },
        encoded_bytes: ROOT_BYTES,
    }
}
