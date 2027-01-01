use super::*;

pub const FABRIC_CRYPTO_KEY_PORT_ID: &str = "molten.fabric.crypto-identity.keys";
pub const FABRIC_CRYPTO_SIGNATURE_PORT_ID: &str = "molten.fabric.crypto-identity.signatures";
pub const FABRIC_CRYPTO_PORT_VERSION: &str = "v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: CryptoAdapterProfile,
    pub admission_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainEnvelope {
    pub domain: SignatureDomain,
    pub domain_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyHandle {
    pub handle: OpaqueKeyHandle,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureOutcome {
    pub metadata: SignatureMetadata,
    pub signature: Vec<u8>,
    pub outcome_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationOutcome {
    pub decision: VerificationDecision,
    pub outcome_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReadback {
    pub status: RedactedAdapterStatus,
    pub status_ref: String,
    pub value: preserves::IOValue,
}

pub struct KeyHandleInput<'a> {
    pub profile: &'a Profile,
    pub purpose: KeyPurpose,
    pub generation: u64,
    pub public_key_ref: &'a str,
    pub backend_class: KeyBackendClass,
    pub backend_ref: &'a str,
    pub currentness: KeyCurrentness,
    pub currentness_evidence_ref: &'a str,
}
