//! The signed operator approval envelope. An operator signs the approval's canonical packed
//! Preserves bytes offline with raw ed25519 (no prehash); the shell accepts the approval only when
//! that signature verifies under the pinned operator key and the approval names that operator.

pub const SIGNED_APPROVAL_SCHEMA: &str = "molten.consensus.signed-operator-approval.v1";
const MAX_APPROVAL_BYTES: usize = 64 * 1024;

/// `approval.json`: the approval's canonical packed bytes and the operator's signature over them,
/// both lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedOperatorApproval {
    pub schema: String,
    pub operator_id: String,
    pub approval_hex: String,
    pub signature_hex: String,
}

/// Verify `envelope` against `operator`, then parse its approval with the kernel parser.
// r[impl molten.fabric_consistency.production_admission_decision]
pub fn verify_signed_approval(
    envelope: &SignedOperatorApproval,
    operator: &super::ApprovalOperator,
) -> crate::error::Result<molten_coordination_core::registry::ConsensusEngineOperatorApproval> {
    if envelope.schema != SIGNED_APPROVAL_SCHEMA || envelope.operator_id != operator.operator_id {
        return Err(denied("signed approval names another schema or operator"));
    }
    if envelope.approval_hex.len() > MAX_APPROVAL_BYTES * 2 {
        return Err(denied("signed approval exceeds its size bound"));
    }
    let bytes = hex::decode(&envelope.approval_hex).map_err(|_| denied("signed approval bytes are not hex"))?;
    let mut signature = [0_u8; ed25519_dalek::SIGNATURE_LENGTH];
    hex::decode_to_slice(&envelope.signature_hex, &mut signature)
        .map_err(|_| denied("signed approval signature is not 64 bytes of hex"))?;
    operator
        .public_key
        .verify_strict(&bytes, &ed25519_dalek::Signature::from_bytes(&signature))
        .map_err(|_| denied("signed approval signature does not verify under the pinned operator key"))?;
    let value = super::canonical_value(&bytes, "signed approval")?;
    let approval = molten_coordination_core::registry::parse_consensus_engine_operator_approval(&value)
        .map_err(crate::error::Failure::from_kernel)?;
    if approval.operator_id != operator.operator_id {
        return Err(denied("signed approval record names another operator"));
    }
    Ok(approval)
}

fn denied(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(format!("production admission source denied: {message}"))
}
