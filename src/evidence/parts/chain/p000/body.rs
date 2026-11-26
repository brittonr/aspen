use molten_evidence_proof_core::chain::append::predicate_context_refs;
use molten_evidence_proof_core::chain::append::predicate_input_refs;
use molten_evidence_proof_core::chain::checkpoint;
use molten_evidence_proof_core::chain::diagnose;
use molten_evidence_proof_core::chain::validate;

use crate::evidence::evidence_failure;

type OrderedSet<T> = std::collections::BTreeSet<T>;
type IoValue = preserves::IOValue;
type Path = std::path::Path;

type Value<T> = preserves::Value<T>;
type MoltenError = crate::error::Failure;
type Result<T> = crate::error::Result<T>;
type SignReceiptInput<'a> = crate::evidence::SignReceiptInput<'a>;
type SignedReceipt = crate::evidence::SignedReceipt;

const EVIDENCE_CHAIN_ANCHOR_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_ANCHOR_SCHEMA;
const EVIDENCE_CHAIN_APPEND_RECEIPT_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_APPEND_RECEIPT_SCHEMA;
const EVIDENCE_CHAIN_CHECKPOINT_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_CHECKPOINT_SCHEMA;
const EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA;
const EVIDENCE_CHAIN_LINK_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_LINK_SCHEMA;
const EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA;
const EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA: &str = crate::preserves_rail::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA;
const EVIDENCE_SIGNED_RECEIPT_SCHEMA: &str = crate::preserves_rail::EVIDENCE_SIGNED_RECEIPT_SCHEMA;

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn sign_receipt(input: &SignReceiptInput<'_>) -> Result<IoValue> {
    crate::evidence::sign_receipt(input)
}

fn string(value: &str) -> IoValue {
    crate::preserves_rail::string(value)
}

fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

fn verify_signed_receipt(
    value: &IoValue,
    required_purpose: &str,
    trust_root: &str,
    key: &str,
) -> Result<SignedReceipt> {
    crate::evidence::verify_signed_receipt(value, required_purpose, trust_root, key)
}

pub use molten_evidence_proof_core::chain::APPEND_VALID_PREDICATE;
pub use molten_evidence_proof_core::chain::CHAIN_EVIDENCE_PURPOSE;
pub use molten_evidence_proof_core::chain::CHECKPOINT_CONTROL_PLANE_MODE;
pub use molten_evidence_proof_core::chain::CHECKPOINT_COVERS_RANGE_PREDICATE;
pub use molten_evidence_proof_core::chain::ChainAnchor;
pub use molten_evidence_proof_core::chain::ChainCheck;
pub use molten_evidence_proof_core::chain::ChainCheckpoint;
pub use molten_evidence_proof_core::chain::ChainCheckpointInput;
pub use molten_evidence_proof_core::chain::ChainContextRef;
pub use molten_evidence_proof_core::chain::ChainDiagnostic;
pub use molten_evidence_proof_core::chain::ChainForkEvidence;
pub use molten_evidence_proof_core::chain::ChainForkEvidenceValueInput;
pub use molten_evidence_proof_core::chain::ChainForkPolicy;
pub use molten_evidence_proof_core::chain::ChainIndex;
pub use molten_evidence_proof_core::chain::ChainLink;
pub use molten_evidence_proof_core::chain::ChainLinkInput;
pub use molten_evidence_proof_core::chain::ChainPayload;
pub use molten_evidence_proof_core::chain::ChainPredicateReceipt;
pub use molten_evidence_proof_core::chain::ChainPredicateReceiptValueInput;
pub use molten_evidence_proof_core::chain::ChainProducer;
pub use molten_evidence_proof_core::chain::ChainScope;
pub use molten_evidence_proof_core::chain::ChainTrellisEvidence;
pub use molten_evidence_proof_core::chain::ChainVerifyReceiptPolicyValueInput;
pub use molten_evidence_proof_core::chain::ChainVerifyReceiptValueInput;
pub use molten_evidence_proof_core::chain::DESCENDS_FROM_ANCHOR_PREDICATE;
pub use molten_evidence_proof_core::chain::GENESIS_VALID_PREDICATE;
pub use molten_evidence_proof_core::chain::SEGMENT_NO_FORK_PREDICATE;
pub use molten_evidence_proof_core::chain::SEGMENT_NO_GAP_PREDICATE;
pub use molten_evidence_proof_core::chain::append_checks;
pub use molten_evidence_proof_core::chain::genesis_checks;
use molten_evidence_proof_core::chain::MAX_EVIDENCE_CHAIN_LINKS;
