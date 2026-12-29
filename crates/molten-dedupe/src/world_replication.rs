//! Durable `redb`-backed deduplication adapter for Wave 9 linearizable world-mesh replication
//! deliveries (`r[aspen.w9.dag_sync_raft_mesh]`).

use std::fmt;

use crate::CheckInput;
use crate::Decision;
use crate::GapPolicy;
use crate::IdempotencyDecisionKind;
use crate::SCOPE_REMOTE_TOPIC;
use crate::check;
use crate::remote_topic_scope_ref;

const MAX_REPLICATION_ID_LEN: usize = 128;
const MAX_POLICY_REFS: usize = 64;

/// Exact typed errors for world-mesh replication deduplication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldReplicationDedupError {
    InvalidIdentifier {
        field: &'static str,
        value: String,
    },
    InvalidContentRef {
        field: &'static str,
        value: String,
    },
    InvalidRaftCoordinates {
        raft_term: u64,
        raft_commit_index: u64,
    },
    PolicyRefLimitExceeded {
        count: usize,
        max: usize,
    },
    ConflictDetected {
        sequence: u64,
        prior_receipt_ref: Option<String>,
    },
    StaleDelivery {
        sequence: u64,
    },
    SequenceGap {
        sequence: u64,
        decision: IdempotencyDecisionKind,
    },
    StoreFailure {
        reason: String,
    },
}

impl fmt::Display for WorldReplicationDedupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidContentRef { field, value } => write!(f, "invalid content ref for {field}: '{value}'"),
            Self::InvalidRaftCoordinates {
                raft_term,
                raft_commit_index,
            } => write!(f, "invalid Raft coordinates term={raft_term} commit_index={raft_commit_index}"),
            Self::PolicyRefLimitExceeded { count, max } => {
                write!(f, "policy_refs count {count} exceeds maximum {max}")
            }
            Self::ConflictDetected {
                sequence,
                prior_receipt_ref,
            } => write!(
                f,
                "world replication sequence {sequence} reused with conflicting payload/head (prior={prior_receipt_ref:?})"
            ),
            Self::StaleDelivery { sequence } => write!(f, "world replication sequence {sequence} is stale"),
            Self::SequenceGap { sequence, decision } => {
                write!(f, "world replication sequence {sequence} produced gap decision {}", decision.as_str())
            }
            Self::StoreFailure { reason } => write!(f, "world replication dedupe store failure: {reason}"),
        }
    }
}

impl std::error::Error for WorldReplicationDedupError {}

/// Request to admit one Raft-anchored world-mesh replication delivery through durable
/// deduplication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldReplicationDedupRequest<'a> {
    pub store_root: &'a std::path::Path,
    pub world_id: &'a str,
    pub branch_id: &'a str,
    pub producer_node: &'a str,
    pub consumer_node: &'a str,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub artifact_ref: &'a str,
    pub head_claim_ref: &'a str,
    pub evidence_proof_ref: &'a str,
    pub policy_refs: &'a [String],
    pub gap_policy: GapPolicy,
}

/// Admitted outcome for a deduplicated world-mesh replication delivery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldReplicationDedupOutcome {
    pub decision_kind: IdempotencyDecisionKind,
    pub should_apply_replication: bool,
    pub receipt_ref: String,
    pub prior_receipt_ref: Option<String>,
    pub decision: Decision,
}

/// Record and classify a Raft-anchored world-mesh replication delivery in the durable `redb`
/// deduplication window.
///
/// - `First`: new monotonic `raft_commit_index` delivery -> `should_apply_replication == true`.
/// - `Duplicate`: exact replay of `(raft_commit_index, artifact_ref, head_claim_ref,
///   evidence_proof_ref)` -> `should_apply_replication == false`, returns prior receipt ref.
/// - `Conflict` / `Stale` / `Gap` / `Retry`: fails closed with exact typed error!
///
/// # Errors
/// Returns [`WorldReplicationDedupError`] on invalid inputs, conflicts, stale/gapped sequences, or
/// durable store errors.
// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn deduplicate_world_mesh_delivery(
    request: &WorldReplicationDedupRequest<'_>,
) -> Result<WorldReplicationDedupOutcome, WorldReplicationDedupError> {
    validate_id("world_id", request.world_id)?;
    validate_id("branch_id", request.branch_id)?;
    validate_id("producer_node", request.producer_node)?;
    validate_id("consumer_node", request.consumer_node)?;
    if request.raft_term == 0 || request.raft_commit_index == 0 {
        return Err(WorldReplicationDedupError::InvalidRaftCoordinates {
            raft_term: request.raft_term,
            raft_commit_index: request.raft_commit_index,
        });
    }
    validate_ref("artifact_ref", request.artifact_ref)?;
    validate_ref("head_claim_ref", request.head_claim_ref)?;
    validate_ref("evidence_proof_ref", request.evidence_proof_ref)?;
    if request.policy_refs.len() > MAX_POLICY_REFS {
        return Err(WorldReplicationDedupError::PolicyRefLimitExceeded {
            count: request.policy_refs.len(),
            max: MAX_POLICY_REFS,
        });
    }
    for policy_ref in request.policy_refs {
        validate_ref("policy_ref", policy_ref)?;
    }

    let topic = format!("world-mesh:{}:{}:term-{}", request.world_id, request.branch_id, request.raft_term);
    let scope_ref = remote_topic_scope_ref(&topic, request.consumer_node).map_err(|err| {
        WorldReplicationDedupError::StoreFailure {
            reason: err.to_string(),
        }
    })?;
    let evidence_refs = vec![
        request.head_claim_ref.to_string(),
        request.evidence_proof_ref.to_string(),
    ];

    let decision = check(CheckInput {
        root: request.store_root,
        scope_profile: SCOPE_REMOTE_TOPIC,
        scope_ref: &scope_ref,
        producer: request.producer_node,
        consumer: request.consumer_node,
        sequence: request.raft_commit_index,
        intent: "world-mesh-replicate-v1",
        payload_ref: request.artifact_ref,
        policy_refs: request.policy_refs,
        evidence_refs: &evidence_refs,
        semantic_result_ref: Some(request.head_claim_ref),
        gap_policy: request.gap_policy,
    })
    .map_err(|err| WorldReplicationDedupError::StoreFailure {
        reason: err.to_string(),
    })?;

    match decision.receipt.decision.as_str() {
        "first" => Ok(WorldReplicationDedupOutcome {
            decision_kind: IdempotencyDecisionKind::First,
            should_apply_replication: decision.should_commit_side_effect,
            receipt_ref: decision.receipt.receipt_ref.clone(),
            prior_receipt_ref: decision.receipt.prior_receipt_ref.clone(),
            decision,
        }),
        "duplicate" => Ok(WorldReplicationDedupOutcome {
            decision_kind: IdempotencyDecisionKind::Duplicate,
            should_apply_replication: false,
            receipt_ref: decision.receipt.receipt_ref.clone(),
            prior_receipt_ref: decision.receipt.prior_receipt_ref.clone(),
            decision,
        }),
        "conflict" => Err(WorldReplicationDedupError::ConflictDetected {
            sequence: request.raft_commit_index,
            prior_receipt_ref: decision.receipt.prior_receipt_ref,
        }),
        "stale" => Err(WorldReplicationDedupError::StaleDelivery {
            sequence: request.raft_commit_index,
        }),
        "gap" => Err(WorldReplicationDedupError::SequenceGap {
            sequence: request.raft_commit_index,
            decision: IdempotencyDecisionKind::Gap,
        }),
        "retry" => Err(WorldReplicationDedupError::SequenceGap {
            sequence: request.raft_commit_index,
            decision: IdempotencyDecisionKind::Retry,
        }),
        other => Err(WorldReplicationDedupError::StoreFailure {
            reason: format!("unexpected dedupe decision '{other}'"),
        }),
    }
}

fn validate_id(field: &'static str, value: &str) -> Result<(), WorldReplicationDedupError> {
    let valid = !value.is_empty()
        && value.len() <= MAX_REPLICATION_ID_LEN
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !valid {
        return Err(WorldReplicationDedupError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_ref(field: &'static str, value: &str) -> Result<(), WorldReplicationDedupError> {
    molten_preserves_shell::validate_content_ref(value).map_err(|_| WorldReplicationDedupError::InvalidContentRef {
        field,
        value: value.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::process_workspace;

    fn ref_of(label: &str) -> String {
        molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
    }

    #[test]
    // r[verify aspen.w9.dag_sync_raft_mesh]
    fn world_mesh_dedupe_suppresses_duplicates_and_rejects_conflicts_and_gaps()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workspace = process_workspace("w9-world-mesh-dedupe")?;
        let policy_refs = vec![ref_of("policy-v1")];
        let artifact_1 = ref_of("world-commit-1");
        let head_1 = ref_of("head-claim-1");
        let proof_1 = ref_of("evidence-proof-1");

        let req = WorldReplicationDedupRequest {
            store_root: workspace.as_ref(),
            world_id: "world-prod-1",
            branch_id: "main",
            producer_node: "node-leader",
            consumer_node: "node-follower-1",
            raft_term: 3,
            raft_commit_index: 1,
            artifact_ref: &artifact_1,
            head_claim_ref: &head_1,
            evidence_proof_ref: &proof_1,
            policy_refs: &policy_refs,
            gap_policy: GapPolicy::Deny,
        };

        // First delivery commits side effect.
        let first = deduplicate_world_mesh_delivery(&req)?;
        assert_eq!(first.decision_kind, IdempotencyDecisionKind::First);
        assert!(first.should_apply_replication);

        // Exact retry is deduplicated with zero side effects.
        let dup = deduplicate_world_mesh_delivery(&req)?;
        assert_eq!(dup.decision_kind, IdempotencyDecisionKind::Duplicate);
        assert!(!dup.should_apply_replication);
        assert_eq!(dup.prior_receipt_ref.as_deref(), Some(first.receipt_ref.as_str()));

        // Reusing sequence 1 with tampered artifact fails closed with ConflictDetected.
        let tampered_artifact = ref_of("world-commit-1-forged");
        let conflict_req = WorldReplicationDedupRequest {
            artifact_ref: &tampered_artifact,
            ..req.clone()
        };
        assert_eq!(
            deduplicate_world_mesh_delivery(&conflict_req),
            Err(WorldReplicationDedupError::ConflictDetected {
                sequence: 1,
                prior_receipt_ref: Some(first.receipt_ref.clone()),
            })
        );

        // Skipping sequence 2 -> 3 fails closed with SequenceGap.
        let gap_req = WorldReplicationDedupRequest {
            raft_commit_index: 3,
            ..req.clone()
        };
        assert_eq!(
            deduplicate_world_mesh_delivery(&gap_req),
            Err(WorldReplicationDedupError::SequenceGap {
                sequence: 3,
                decision: IdempotencyDecisionKind::Gap,
            })
        );

        // Zero Raft term fails closed.
        let bad_term = WorldReplicationDedupRequest { raft_term: 0, ..req };
        assert_eq!(
            deduplicate_world_mesh_delivery(&bad_term),
            Err(WorldReplicationDedupError::InvalidRaftCoordinates {
                raft_term: 0,
                raft_commit_index: 1,
            })
        );
        Ok(())
    }
}
