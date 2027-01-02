//! Durable `redb`-backed deduplication adapter for Wave 9 linearizable world-mesh replication
//! deliveries (`r[aspen.w9.dag_sync_raft_mesh]`).

#[cfg(test)]
mod tests;

const MAX_REPLICATION_ID_LEN: usize = 128;
const MAX_POLICY_REFS: usize = 64;

/// Exact typed errors for world-mesh replication deduplication.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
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
        decision: crate::IdempotencyDecisionKind,
    },
    StoreFailure {
        reason: String,
    },
}

impl std::fmt::Display for WorldReplicationDedupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
    pub gap_policy: crate::GapPolicy,
}

/// Admitted outcome for a deduplicated world-mesh replication delivery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldReplicationDedupOutcome {
    pub decision_kind: crate::IdempotencyDecisionKind,
    pub should_apply_replication: bool,
    pub receipt_ref: String,
    pub prior_receipt_ref: Option<String>,
    pub decision: crate::Decision,
}

/// Record and classify a Raft-anchored world-mesh replication delivery in the durable `redb`
/// deduplication window.
///
/// # Errors
/// Returns [`WorldReplicationDedupError`] on invalid inputs, conflicts, stale/gapped sequences, or
/// durable store errors.
// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn deduplicate_world_mesh_delivery(
    request: &WorldReplicationDedupRequest<'_>,
) -> Result<WorldReplicationDedupOutcome, WorldReplicationDedupError> {
    validate_dedup_request(request)?;

    let topic = format!("world-mesh:{}:{}:term-{}", request.world_id, request.branch_id, request.raft_term);
    let scope_ref = crate::remote_topic_scope_ref(crate::RemoteTopicScope {
        topic: &topic,
        consumer_peer: request.consumer_node,
    })
    .map_err(|err| WorldReplicationDedupError::StoreFailure {
        reason: err.to_string(),
    })?;
    let evidence_refs = vec![
        request.head_claim_ref.to_string(),
        request.evidence_proof_ref.to_string(),
    ];

    let decision = crate::check(crate::CheckInput {
        root: request.store_root,
        scope_profile: crate::SCOPE_REMOTE_TOPIC,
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
    debug_assert!(!scope_ref.is_empty());
    debug_assert_eq!(evidence_refs.len(), 2);

    classify_dedup_decision(request.raft_commit_index, decision)
}

#[derive(Clone, Copy)]
struct Field(&'static str);

fn validate_dedup_request(request: &WorldReplicationDedupRequest<'_>) -> Result<(), WorldReplicationDedupError> {
    validate_id(Field("world_id"), request.world_id)?;
    validate_id(Field("branch_id"), request.branch_id)?;
    validate_id(Field("producer_node"), request.producer_node)?;
    validate_id(Field("consumer_node"), request.consumer_node)?;
    if request.raft_term == 0 || request.raft_commit_index == 0 {
        return Err(WorldReplicationDedupError::InvalidRaftCoordinates {
            raft_term: request.raft_term,
            raft_commit_index: request.raft_commit_index,
        });
    }
    validate_ref(Field("artifact_ref"), request.artifact_ref)?;
    validate_ref(Field("head_claim_ref"), request.head_claim_ref)?;
    validate_ref(Field("evidence_proof_ref"), request.evidence_proof_ref)?;
    if request.policy_refs.len() > MAX_POLICY_REFS {
        return Err(WorldReplicationDedupError::PolicyRefLimitExceeded {
            count: request.policy_refs.len(),
            max: MAX_POLICY_REFS,
        });
    }
    for policy_ref in request.policy_refs {
        validate_ref(Field("policy_ref"), policy_ref)?;
    }
    debug_assert!(request.raft_term > 0 && request.raft_commit_index > 0);
    debug_assert!(request.policy_refs.len() <= MAX_POLICY_REFS);
    Ok(())
}

fn classify_dedup_decision(
    sequence: u64,
    decision: crate::Decision,
) -> Result<WorldReplicationDedupOutcome, WorldReplicationDedupError> {
    match decision.receipt.decision.as_str() {
        "first" => Ok(WorldReplicationDedupOutcome {
            decision_kind: crate::IdempotencyDecisionKind::First,
            should_apply_replication: decision.should_commit_side_effect,
            receipt_ref: decision.receipt.receipt_ref.clone(),
            prior_receipt_ref: decision.receipt.prior_receipt_ref.clone(),
            decision,
        }),
        "duplicate" => Ok(WorldReplicationDedupOutcome {
            decision_kind: crate::IdempotencyDecisionKind::Duplicate,
            should_apply_replication: false,
            receipt_ref: decision.receipt.receipt_ref.clone(),
            prior_receipt_ref: decision.receipt.prior_receipt_ref.clone(),
            decision,
        }),
        "conflict" => Err(WorldReplicationDedupError::ConflictDetected {
            sequence,
            prior_receipt_ref: decision.receipt.prior_receipt_ref,
        }),
        "stale" => Err(WorldReplicationDedupError::StaleDelivery { sequence }),
        "gap" => Err(WorldReplicationDedupError::SequenceGap {
            sequence,
            decision: crate::IdempotencyDecisionKind::Gap,
        }),
        "retry" => Err(WorldReplicationDedupError::SequenceGap {
            sequence,
            decision: crate::IdempotencyDecisionKind::Retry,
        }),
        other => Err(WorldReplicationDedupError::StoreFailure {
            reason: format!("unexpected dedupe decision '{other}'"),
        }),
    }
}

fn validate_id(field: Field, value: &str) -> Result<(), WorldReplicationDedupError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_REPLICATION_ID_LEN
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(WorldReplicationDedupError::InvalidIdentifier {
            field: field.0,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_ref(field: Field, value: &str) -> Result<(), WorldReplicationDedupError> {
    molten_preserves_shell::validate_content_ref(value).map_err(|_| WorldReplicationDedupError::InvalidContentRef {
        field: field.0,
        value: value.to_string(),
    })
}
