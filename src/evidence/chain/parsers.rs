use super::*;

mod codecs {
    use super::*;

    pub fn chain_verify_receipt_value(input: &ChainVerifyReceiptValueInput<'_>) -> Result<IoValue> {
        unpacked(&molten_evidence_proof_core::lineage::chain_verify_receipt_value(input))
    }

    pub fn chain_verify_receipt_value_with_policy(input: &ChainVerifyReceiptPolicyValueInput<'_>) -> Result<IoValue> {
        unpacked(&molten_evidence_proof_core::lineage::chain_verify_receipt_value_with_policy(input))
    }

    pub fn chain_predicate_receipt_value(input: &ChainPredicateReceiptValueInput<'_>) -> Result<IoValue> {
        unpacked(&molten_evidence_proof_core::lineage::chain_predicate_receipt_value(input))
    }

    pub fn chain_fork_record_value(input: &ChainForkRecordValueInput<'_>) -> Result<IoValue> {
        unpacked(&molten_evidence_proof_core::lineage::chain_fork_record_value(input))
    }

    pub fn parse_chain_link(value: &IoValue) -> Result<ChainLink> {
        kernel(molten_evidence_proof_core::lineage::parse_chain_link(&crate::proofs::packed(value)?))
    }

    pub fn parse_chain_predicate_receipt(value: &IoValue) -> Result<ChainPredicateReceipt> {
        kernel(molten_evidence_proof_core::lineage::parse_chain_predicate_receipt(&crate::proofs::packed(value)?))
    }

    pub fn parse_chain_fork_record(value: &IoValue) -> Result<ChainForkRecord> {
        kernel(molten_evidence_proof_core::lineage::parse_chain_fork_record(&crate::proofs::packed(value)?))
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
}

pub use self::codecs::*;

pub fn sign_chain_receipt(
    receipt: &IoValue,
    signer: &str,
    trust_root: &str,
    key: &str,
    parents: &[String],
) -> Result<IoValue> {
    let receipt = crate::proofs::packed(receipt)?;
    let signed = molten_evidence_proof_core::lineage::sign_chain_receipt(
        &receipt,
        &molten_evidence_proof_core::lineage::SignChainReceiptInput {
            signer,
            trust_root,
            key,
            parents,
        },
    );
    unpacked(&kernel(signed)?)
}

pub fn verify_signed_chain_receipt(
    value: &IoValue,
    trust_root: &str,
    key: &str,
) -> Result<crate::proofs::SignedReceipt> {
    let value = crate::proofs::packed(value)?;
    kernel(molten_evidence_proof_core::lineage::verify_signed_chain_receipt(
        &value,
        &molten_evidence_proof_core::lineage::ChainReceiptVerificationKey { trust_root, key },
    ))
}
