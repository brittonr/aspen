use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const BASE_BYTES: &[u8] = b"world-distribution-base";
pub(super) const CHILD_BYTES: &[u8] = b"world-distribution-child";
pub(super) const ALTERNATE_BYTES: &[u8] = b"world-distribution-alternate";
pub(super) const ENCODED_ROOT_BYTES: u64 = 64;
pub(super) const CURRENT_GENERATION: u64 = 1;
pub(super) const NEXT_GENERATION: u64 = CURRENT_GENERATION + 1;
pub(super) const DESIRED_REPLICAS: usize = 2;
const MINIMUM_REPLICAS: usize = 1;
const MINIMUM_DOMAINS: usize = 2;
const MAX_ATTEMPTS: u32 = 3;
const TRANSFER_LIMIT: usize = 64;
const QUEUE_LIMIT: usize = 128;
const TIMER_LIMIT: usize = 16;

pub(super) fn fixture_projection() -> ReplicaDagProjection {
    project_replica_dag(&fixture_projection_input()).expect("world DAG projection")
}

pub(super) fn fixture_projection_input() -> ReplicaDagProjectionInput {
    let roots = logical_roots();
    let base_ref = commit_ref(BASE_BYTES);
    let child_ref = commit_ref(CHILD_BYTES);
    debug_assert_ne!(base_ref, child_ref);
    debug_assert!(!roots.is_empty());
    ReplicaDagProjectionInput {
        requested: child_ref.clone(),
        commits: vec![
            ReplicaCommitObject {
                commit_ref: base_ref.clone(),
                core: logical_base(Vec::new(), &roots),
                canonical_bytes: BASE_BYTES.to_vec(),
            },
            ReplicaCommitObject {
                commit_ref: child_ref,
                core: logical_base(vec![base_ref], &roots),
                canonical_bytes: CHILD_BYTES.to_vec(),
            },
        ],
        roots: roots
            .iter()
            .map(|root| ReplicaRootObject {
                root: root.clone(),
                schema_ref: crate::dag_sync::DagSchemaRef::new(reference(&format!("schema:{}", root.kind().as_str())))
                    .expect("root schema ref"),
                encoded_bytes: ENCODED_ROOT_BYTES,
            })
            .collect(),
        bounds: replica_bounds(),
    }
}

pub(super) fn sync_context(
    inventory: Vec<ReplicaObjectRef>,
    strategy: crate::dag_sync::GraphPullStrategy,
) -> ReplicaSyncContext {
    ReplicaSyncContext {
        inventory,
        progress: None,
        peers: vec![crate::dag_sync::GraphPeerId::new(reference("dag-peer")).expect("peer ref")],
        epoch_ref: crate::dag_sync::DagEpochRef::new(reference("dag-epoch")).expect("epoch ref"),
        generation: CURRENT_GENERATION,
        policy_ref: crate::dag_sync::DagPolicyRef::new(reference("dag-policy")).expect("policy ref"),
        strategy,
        bounds: crate::dag_sync::GraphBounds {
            max_nodes: MAX_WORLD_DISTRIBUTION_OBJECTS,
            max_edges: crate::dag_sync::MAX_DAG_EDGES,
            max_roots: crate::dag_sync::MAX_DAG_ROOTS,
            max_depth: crate::dag_sync::MAX_DAG_DEPTH,
            max_bytes: MAX_WORLD_DISTRIBUTION_BYTES,
            max_steps: MAX_WORLD_DISTRIBUTION_OBJECTS,
            max_peers: crate::dag_sync::MAX_DAG_PEERS,
        },
    }
}

pub(super) fn replication_profile() -> ReplicaReplicationProfile {
    ReplicaReplicationProfile {
        service_id: "world-distribution-test".to_string(),
        generation: CURRENT_GENERATION,
        membership_epoch: CURRENT_GENERATION,
        placement_epoch: CURRENT_GENERATION,
        authority_ref: reference("replication-authority"),
        identity_ref: reference("replication-identity"),
        content_profile_ref: reference("replication-content-profile"),
        transport_profile_ref: reference("replication-transport-profile"),
        retention_policy_ref: reference("replication-retention-policy"),
        evidence_profile_ref: reference("replication-evidence-profile"),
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

pub(super) fn claim_request(is_authority_admitted: bool) -> ReplicaClaimAdmissionRequest {
    let root = commit_ref(BASE_BYTES);
    let left = commit_ref(CHILD_BYTES);
    let right = commit_ref(ALTERNATE_BYTES);
    let policy_ref = crate::world_head::WorldHeadPolicyRef::new(reference("claim-policy")).expect("claim policy");
    let branch = crate::world_head::TipBranchId::new("main").expect("branch");
    let current = crate::world_head::TipState {
        branch_id: branch.clone(),
        branch_class: crate::world_head::TipBranchClass::Local,
        head: root.clone(),
        generation: CURRENT_GENERATION,
        policy_ref: policy_ref.clone(),
    };
    let policy = crate::world_head::TipPolicy {
        policy_ref: policy_ref.clone(),
        allowed_branch_classes: std::collections::BTreeSet::from([crate::world_head::TipBranchClass::Local]),
        allowed_purposes: std::collections::BTreeSet::from([crate::world_head::TipPurpose::Advance]),
        allowed_signer_roles: std::collections::BTreeSet::from([crate::world_head::TipSignerRole::Maintainer]),
        signature_threshold: MINIMUM_REPLICAS,
        max_conflicts: crate::world_head::MAX_WORLD_HEAD_CONFLICTS,
        allow_recovery: false,
        require_independent_recovery_currentness: false,
    };
    let history = vec![
        crate::world_head::TipCommitHistoryNode {
            commit: root.clone(),
            parents: Vec::new(),
        },
        crate::world_head::TipCommitHistoryNode {
            commit: left.clone(),
            parents: vec![root.clone()],
        },
        crate::world_head::TipCommitHistoryNode {
            commit: right.clone(),
            parents: vec![root.clone()],
        },
    ];
    let claims: Vec<_> = [("left-claim", left), ("right-claim", right)]
        .into_iter()
        .map(|(label, successor)| remote_claim(label, successor, &root, &branch, &policy_ref, is_authority_admitted))
        .collect();
    debug_assert_eq!(claims.len(), 2);
    debug_assert_eq!(history.len(), 3);
    ReplicaClaimAdmissionRequest {
        claims,
        current: Some(current),
        history,
        policy,
        bounds: crate::world_head::TipBounds::standard(),
        max_claims: MAX_WORLD_DISTRIBUTION_CLAIMS,
    }
}

pub(super) fn complete_retention_classes() -> Vec<ReplicaKeepClassObservation> {
    ReplicaKeepClass::all()
        .into_iter()
        .map(|class| ReplicaKeepClassObservation {
            class,
            owner_ref: reference(&format!("owner:{}", class.as_str())),
            roots: Vec::new(),
            observed: true,
            evidence_refs: vec![reference(&format!("evidence:{}", class.as_str()))],
        })
        .collect()
}

pub(super) fn commit_ref(bytes: &[u8]) -> crate::world_commit::WorldCommitRef {
    crate::world_commit::identify_revision(bytes).expect("commit fixture identity")
}

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn logical_base(
    parents: Vec<crate::world_commit::WorldCommitRef>,
    roots: &[crate::world_commit::RevisionRootRef],
) -> crate::world_commit::RevisionBase {
    crate::world_commit::RevisionBase {
        version: crate::world_commit::RevisionVersion::V1,
        profile: crate::world_commit::SnapshotProfile {
            kind: crate::world_commit::SnapshotProfileKind::Logical,
            profile_ref: crate::world_commit::SnapshotProfileRef::new(reference("logical-profile"))
                .expect("profile ref"),
            cohort_ref: None,
        },
        parents,
        roots: roots.to_vec(),
        completeness: crate::world_commit::CompletenessClaim::for_profile(
            crate::world_commit::SnapshotProfileKind::Logical,
        ),
    }
}

fn logical_roots() -> Vec<crate::world_commit::RevisionRootRef> {
    crate::world_commit::SnapshotProfileKind::Logical
        .required_roots()
        .iter()
        .map(|kind| {
            crate::world_commit::RevisionRootRef::parse(*kind, reference(&format!("root:{}", kind.as_str())))
                .expect("root ref")
        })
        .collect()
}

fn replica_bounds() -> crate::world_commit::RevisionBounds {
    crate::world_commit::RevisionBounds {
        max_parents: crate::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: crate::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: crate::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: MAX_WORLD_DISTRIBUTION_OBJECTS,
    }
}

fn remote_claim(
    label: &str,
    successor: crate::world_commit::WorldCommitRef,
    root: &crate::world_commit::WorldCommitRef,
    branch: &crate::world_head::TipBranchId,
    policy_ref: &crate::world_head::WorldHeadPolicyRef,
    is_authority_admitted: bool,
) -> RemoteReplicaHeadClaim {
    RemoteReplicaHeadClaim {
        peer_ref: reference(&format!("peer:{label}")),
        claim_ref: crate::world_head::WorldHeadClaimRef::new(reference(label)).expect("claim ref"),
        claim: crate::world_head::TipClaim {
            branch_id: branch.clone(),
            branch_class: crate::world_head::TipBranchClass::Local,
            expected_head: Some(root.clone()),
            successor_head: successor,
            expected_generation: CURRENT_GENERATION,
            successor_generation: NEXT_GENERATION,
            purpose: crate::world_head::TipPurpose::Advance,
            policy_ref: policy_ref.clone(),
            source_heads: Vec::new(),
        },
        authentication: crate::world_head::TipAuthenticationObservation {
            statement_ref: crate::world_head::WorldHeadStatementRef::new(reference(&format!("statement:{label}")))
                .expect("statement ref"),
            decision_ref: crate::world_head::WorldHeadAuthenticationDecisionRef::new(reference(&format!(
                "authn:{label}"
            )))
            .expect("authentication ref"),
            passed: true,
            purpose_matches: true,
            policy_matches: true,
            signers: vec![crate::world_head::TipSignerObservation {
                key_identity_ref: reference(&format!("key:{label}")),
                role: Some(crate::world_head::TipSignerRole::Maintainer),
                authenticated: true,
                current: true,
                revoked: false,
                authority_admitted: true,
            }],
        },
        authority: crate::world_head::TipAuthorityObservation {
            authority_ref: crate::world_head::WorldHeadAuthorityRef::new(reference(&format!("authority:{label}")))
                .expect("authority ref"),
            policy_ref: policy_ref.clone(),
            admitted: is_authority_admitted,
            observed_generation: CURRENT_GENERATION,
        },
        currentness: crate::world_head::TipCurrentnessObservation {
            durable_generation_observed: true,
            independent_ref: None,
        },
        encoded_bytes: ENCODED_ROOT_BYTES,
    }
}
