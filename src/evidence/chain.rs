//! Scoped hash-chain evidence continuity over the local ledger.
//!
//! Chain links in this module are local evidence-continuity records. They are deliberately scoped
//! by `(scope, id, epoch)` and do not provide a global actor-message order, fork-choice protocol,
//! cryptocurrency ledger, or ambient authority. A link's identity is only the Blake3 hash of its
//! canonical Preserves bytes; linking names payload refs without rewriting the payloads.
//!
//! The chain kernel lives in `molten-evidence-proof-core`. This shell binds its
//! `ChainArtifactStore` port to the ledger under a node-state root and keeps the `IOValue`
//! signatures callers use. Ledger failures pass through with their own class, and a kernel value
//! the rail bridge cannot convert is a failure the encoders return rather than a panic.

pub use molten_evidence_proof_core::lineage::APPEND_VALID_PREDICATE;
pub use molten_evidence_proof_core::lineage::CHAIN_EVIDENCE_PURPOSE;
pub use molten_evidence_proof_core::lineage::CHECKPOINT_CONTROL_PLANE_MODE;
pub use molten_evidence_proof_core::lineage::CHECKPOINT_COVERS_RANGE_PREDICATE;
pub use molten_evidence_proof_core::lineage::ChainAnchor;
pub use molten_evidence_proof_core::lineage::ChainCheck;
pub use molten_evidence_proof_core::lineage::ChainCheckpoint;
pub use molten_evidence_proof_core::lineage::ChainCheckpointInput;
pub use molten_evidence_proof_core::lineage::ChainContextRef;
pub use molten_evidence_proof_core::lineage::ChainDiagnostic;
pub use molten_evidence_proof_core::lineage::ChainForkEvidence;
pub use molten_evidence_proof_core::lineage::ChainForkEvidenceValueInput;
pub use molten_evidence_proof_core::lineage::ChainForkPolicy;
pub use molten_evidence_proof_core::lineage::ChainIndex;
pub use molten_evidence_proof_core::lineage::ChainLink;
pub use molten_evidence_proof_core::lineage::ChainLinkInput;
pub use molten_evidence_proof_core::lineage::ChainPayload;
pub use molten_evidence_proof_core::lineage::ChainPredicateReceipt;
pub use molten_evidence_proof_core::lineage::ChainPredicateReceiptValueInput;
pub use molten_evidence_proof_core::lineage::ChainProducer;
pub use molten_evidence_proof_core::lineage::ChainScope;
pub use molten_evidence_proof_core::lineage::ChainTrellisEvidence;
pub use molten_evidence_proof_core::lineage::ChainVerifyReceiptPolicyValueInput;
pub use molten_evidence_proof_core::lineage::ChainVerifyReceiptValueInput;
pub use molten_evidence_proof_core::lineage::DESCENDS_FROM_ANCHOR_PREDICATE;
pub use molten_evidence_proof_core::lineage::GENESIS_VALID_PREDICATE;
pub use molten_evidence_proof_core::lineage::SEGMENT_NO_FORK_PREDICATE;
pub use molten_evidence_proof_core::lineage::SEGMENT_NO_GAP_PREDICATE;
pub use molten_evidence_proof_core::lineage::append_checks;
pub use molten_evidence_proof_core::lineage::genesis_checks;
use molten_evidence_proof_core::lineage::port::ChainArtifactStore;
pub use molten_evidence_proof_core::lineage::signed_receipt_payload;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Path = std::path::Path;
type Failure = crate::failures::Failure;
type Result<T> = crate::failures::Result<T>;
type ChainError = molten_evidence_proof_core::lineage::port::ChainError<Failure>;

pub type ChainAppend = molten_evidence_proof_core::lineage::ChainAppend<IoValue>;
pub type ChainVerify = molten_evidence_proof_core::lineage::ChainVerify<IoValue>;

/// The ledger under `root`, as the kernel's chain artifact store.
struct LedgerChainStore<'a> {
    root: &'a Path,
}

impl ChainArtifactStore for LedgerChainStore<'_> {
    type Error = Failure;

    fn read(&self, artifact_ref: &str) -> Result<PackedValue> {
        crate::proofs::packed(&crate::journal::read_artifact(self.root, artifact_ref)?)
    }

    /// The ledger read verifies the content ref, so a probe is that read without the conversion.
    fn probe(&self, artifact_ref: &str) -> Result<()> {
        crate::journal::read_artifact(self.root, artifact_ref).map(drop)
    }

    fn import(&mut self, value: &PackedValue) -> Result<String> {
        Ok(crate::journal::import_artifact(self.root, &crate::proofs::unpacked(value)?)?.artifact_ref)
    }

    fn list(&self) -> Result<Vec<molten_evidence_proof_core::lineage::port::ChainArtifactEntry>> {
        let entries = crate::journal::list_artifacts(self.root)?;
        Ok(entries
            .into_iter()
            .map(|entry| molten_evidence_proof_core::lineage::port::ChainArtifactEntry {
                artifact_ref: entry.artifact_ref,
                artifact_kind: entry.artifact_kind,
            })
            .collect())
    }
}

/// A chain refusal as the shell's failure: a ledger failure stays as it was raised, and a kernel
/// refusal keeps its class.
fn chain_failure(error: ChainError) -> Failure {
    match error {
        ChainError::Store(failure) => failure,
        ChainError::Evidence(error) => crate::proofs::evidence_failure(error),
    }
}

fn kernel<T>(result: molten_evidence_proof_core::denial::Result<T>) -> Result<T> {
    result.map_err(crate::proofs::evidence_failure)
}

/// A kernel-built chain value as `IOValue`, through the rail bridge.
fn unpacked(value: &PackedValue) -> Result<IoValue> {
    crate::proofs::unpacked(value)
}

pub fn chain_link_value(input: &ChainLinkInput) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_link_value(input))
}

pub fn chain_link_ref(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub fn build_chain_index(root: &Path) -> Result<ChainIndex> {
    molten_evidence_proof_core::lineage::build_chain_index(&LedgerChainStore { root }).map_err(chain_failure)
}

pub fn append_chain_link(root: &Path, value: &IoValue) -> Result<ChainAppend> {
    let mut store = LedgerChainStore { root };
    let appended = molten_evidence_proof_core::lineage::append_chain_link(&mut store, &crate::proofs::packed(value)?);
    appended.map_err(chain_failure)?.try_map_value(|value| unpacked(&value))
}

pub fn chain_append_receipt_value(
    link: &ChainLink,
    head_before: Option<&str>,
    predicate_receipt_ref: &str,
) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_append_receipt_value(
        link,
        head_before,
        predicate_receipt_ref,
    ))
}

pub fn chain_anchor_value(
    chain: &ChainScope,
    link_ref: &str,
    policy_refs: &[String],
    producer: &ChainProducer,
) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_anchor_value(chain, link_ref, policy_refs, producer))
}

pub fn publish_chain_anchor(
    root: &Path,
    chain: &ChainScope,
    link_ref: &str,
    policy_refs: &[String],
    producer: &ChainProducer,
) -> Result<ChainAnchor> {
    let mut store = LedgerChainStore { root };
    molten_evidence_proof_core::lineage::publish_chain_anchor(&mut store, chain, link_ref, policy_refs, producer)
        .map_err(chain_failure)
}

pub fn chain_checkpoint_value(input: &ChainCheckpointInput) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_checkpoint_value(input))
}

pub fn accept_chain_checkpoint(root: &Path, input: &ChainCheckpointInput) -> Result<ChainCheckpoint> {
    let mut store = LedgerChainStore { root };
    molten_evidence_proof_core::lineage::accept_chain_checkpoint(&mut store, input).map_err(chain_failure)
}

pub fn validate_chain_checkpoint_freshness(
    root: &Path,
    chain: &ChainScope,
    checkpoint_ref: &str,
    expected_head: Option<&str>,
) -> Result<ChainCheckpoint> {
    let store = LedgerChainStore { root };
    molten_evidence_proof_core::lineage::validate_chain_checkpoint_freshness(
        &store,
        chain,
        checkpoint_ref,
        expected_head,
    )
    .map_err(chain_failure)
}

pub fn verify_chain_segment(
    root: &Path,
    chain: &ChainScope,
    anchor_ref: Option<&str>,
    expected_head: Option<&str>,
) -> Result<ChainVerify> {
    verify_chain_segment_with_policy(root, chain, anchor_ref, expected_head, ChainForkPolicy::RejectUnexpectedForks)
}

pub fn verify_chain_segment_with_policy(
    root: &Path,
    chain: &ChainScope,
    anchor_ref: Option<&str>,
    expected_head: Option<&str>,
    fork_policy: ChainForkPolicy,
) -> Result<ChainVerify> {
    let mut store = LedgerChainStore { root };
    let verified = molten_evidence_proof_core::lineage::verify_chain_segment_with_policy(
        &mut store,
        chain,
        anchor_ref,
        expected_head,
        fork_policy,
    );
    verified.map_err(chain_failure)?.try_map_value(|value| unpacked(&value))
}

pub fn chain_verify_receipt_value(input: &ChainVerifyReceiptValueInput<'_>) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_verify_receipt_value(input))
}

pub fn chain_verify_receipt_value_with_policy(input: &ChainVerifyReceiptPolicyValueInput<'_>) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_verify_receipt_value_with_policy(input))
}

pub fn chain_predicate_receipt_value(input: &ChainPredicateReceiptValueInput<'_>) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_predicate_receipt_value(input))
}

pub fn chain_fork_evidence_value(input: &ChainForkEvidenceValueInput<'_>) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::lineage::chain_fork_evidence_value(input))
}

pub fn parse_chain_link(value: &IoValue) -> Result<ChainLink> {
    kernel(molten_evidence_proof_core::lineage::parse_chain_link(&crate::proofs::packed(value)?))
}

pub fn parse_chain_predicate_receipt(value: &IoValue) -> Result<ChainPredicateReceipt> {
    kernel(molten_evidence_proof_core::lineage::parse_chain_predicate_receipt(&crate::proofs::packed(value)?))
}

pub fn parse_chain_fork_evidence(value: &IoValue) -> Result<ChainForkEvidence> {
    kernel(molten_evidence_proof_core::lineage::parse_chain_fork_evidence(&crate::proofs::packed(value)?))
}

pub fn parse_chain_anchor(value: &IoValue) -> Result<ChainAnchor> {
    kernel(molten_evidence_proof_core::lineage::parse_chain_anchor(&crate::proofs::packed(value)?))
}

pub fn parse_chain_checkpoint(value: &IoValue) -> Result<ChainCheckpoint> {
    kernel(molten_evidence_proof_core::lineage::parse_chain_checkpoint(&crate::proofs::packed(value)?))
}

pub fn validate_genesis(link: &ChainLink) -> Result<()> {
    kernel(molten_evidence_proof_core::lineage::validate_genesis(link))
}

pub fn validate_append(previous: &ChainLink, link: &ChainLink) -> Result<()> {
    kernel(molten_evidence_proof_core::lineage::validate_append(previous, link))
}

pub fn sign_chain_receipt(
    receipt: &IoValue,
    signer: &str,
    trust_root: &str,
    key: &str,
    parents: &[String],
) -> Result<IoValue> {
    let receipt = crate::proofs::packed(receipt)?;
    let signed = molten_evidence_proof_core::lineage::sign_chain_receipt(&receipt, signer, trust_root, key, parents);
    unpacked(&kernel(signed)?)
}

pub fn verify_signed_chain_receipt(
    value: &IoValue,
    trust_root: &str,
    key: &str,
) -> Result<crate::proofs::SignedReceipt> {
    let value = crate::proofs::packed(value)?;
    kernel(molten_evidence_proof_core::lineage::verify_signed_chain_receipt(&value, trust_root, key))
}

#[cfg(test)]
#[path = "chain/tests/mod.rs"]
mod tests;
