const WORLD_MESH_PRESERVES_CONTEXT: &str = "onixresearch.molten.dag-sync.world-mesh-receipt.v1";
const MAX_WORLD_MESH_RECEIPT_BYTES: usize = 1_048_576;

pub(super) fn compute_proof_digest(receipt: &super::super::ReplicationReceipt) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(super::super::WORLD_MESH_DOMAIN_V1);
    super::super::model::update_field(&mut hasher, receipt.schema.as_bytes());
    super::super::model::update_field(&mut hasher, receipt.world_id.as_bytes());
    super::super::model::update_field(&mut hasher, receipt.branch_id.as_bytes());
    hasher.update(&receipt.raft_term.to_be_bytes());
    hasher.update(&receipt.raft_commit_index.to_be_bytes());
    super::super::model::update_field(&mut hasher, receipt.head_claim_digest.as_bytes());
    super::super::model::update_field(&mut hasher, receipt.head_commit_digest.as_bytes());
    super::super::model::update_field(&mut hasher, receipt.prolly_root_digest.as_bytes());
    hash_string_slice(&mut hasher, &receipt.dag_root_refs);
    hash_string_slice(&mut hasher, &receipt.replicated_digests);
    hash_string_slice(&mut hasher, &receipt.early_cutoff_skipped_digests);
    hash_string_slice(&mut hasher, &receipt.deduplicated_digests);
    hash_string_slice(&mut hasher, &receipt.verified_evidence_proof_digests);
    hasher.finalize().to_hex().to_string()
}

fn hash_string_slice(hasher: &mut blake3::Hasher, items: &[String]) {
    hasher.update(&(items.len() as u64).to_be_bytes());
    for item in items {
        super::super::model::update_field(hasher, item.as_bytes());
    }
}

pub(super) fn encode_canonical_proof(
    receipt: &super::super::ReplicationReceipt,
) -> Result<crate::CanonicalGraphEntry, super::super::ReplicationFailure> {
    let value = molten_preserves_shell::record(super::super::WORLD_MESH_RECEIPT_RECORD, vec![
        field("schema", molten_preserves_shell::string(&receipt.schema)),
        field("world-id", molten_preserves_shell::string(&receipt.world_id)),
        field("branch-id", molten_preserves_shell::string(&receipt.branch_id)),
        field("raft-term", preserves::IOValue::new(receipt.raft_term)),
        field("raft-commit-index", preserves::IOValue::new(receipt.raft_commit_index)),
        field("head-claim-digest", molten_preserves_shell::string(&receipt.head_claim_digest)),
        field("head-commit-digest", molten_preserves_shell::string(&receipt.head_commit_digest)),
        field("prolly-root-digest", molten_preserves_shell::string(&receipt.prolly_root_digest)),
        field("dag-root-refs", string_seq(&receipt.dag_root_refs)),
        field("replicated-digests", string_seq(&receipt.replicated_digests)),
        field("early-cutoff-skipped-digests", string_seq(&receipt.early_cutoff_skipped_digests)),
        field("deduplicated-digests", string_seq(&receipt.deduplicated_digests)),
        field("verified-evidence-proof-digests", string_seq(&receipt.verified_evidence_proof_digests)),
        field("receipt-digest", molten_preserves_shell::string(&receipt.receipt_digest)),
    ]);
    let max_bytes = u64::try_from(MAX_WORLD_MESH_RECEIPT_BYTES).map_err(|_| {
        super::super::ReplicationFailure::CanonicalEncodingFailed {
            reason: String::from("world mesh receipt byte limit overflow"),
        }
    })?;
    debug_assert!(!receipt.schema.is_empty());
    debug_assert!(max_bytes > 0);
    molten_preserves_shell::bounded_keyed_canonical_record(
        molten_preserves_shell::KeyedRecordScope {
            context: WORLD_MESH_PRESERVES_CONTEXT,
            kind: super::super::WORLD_MESH_RECEIPT_RECORD,
        },
        value,
        Some(max_bytes),
    )
    .map_err(|err| super::super::ReplicationFailure::CanonicalEncodingFailed {
        reason: err.to_string(),
    })
}

fn field(name: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(name, vec![value])
}

fn string_seq(items: &[String]) -> preserves::IOValue {
    preserves::IOValue::new(items.iter().map(molten_preserves_shell::string).collect::<Vec<_>>())
}
