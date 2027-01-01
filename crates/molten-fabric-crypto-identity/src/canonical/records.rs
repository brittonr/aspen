mod ops;
mod types;

pub use self::ops::*;
pub use self::types::*;
use super::*;

pub(super) const CRYPTO_PROFILE_RECORD: &str = "fabric-crypto-adapter-profile-v1";
pub(super) const CRYPTO_HANDLE_RECORD: &str = "fabric-crypto-key-handle-v1";
pub(super) const SIGNATURE_DOMAIN_RECORD: &str = "fabric-crypto-signature-domain-v1";
pub(super) const SIGNATURE_OUTCOME_RECORD: &str = "fabric-crypto-signature-outcome-v1";
pub(super) const VERIFICATION_OUTCOME_RECORD: &str = "fabric-crypto-verification-outcome-v1";
pub(super) const CRYPTO_STATUS_RECORD: &str = "fabric-crypto-status-v1";
pub(super) const CRYPTO_STATUS_HANDLE_RECORD: &str = "fabric-crypto-status-v2";
pub(super) const FABRIC_CRYPTO_PORT_COUNT: usize = 2;

pub(crate) fn signature_value(metadata: &SignatureMetadata, signature: &[u8]) -> preserves::IOValue {
    molten_preserves_shell::record(SIGNATURE_OUTCOME_RECORD, vec![
        molten_preserves_shell::string(CRYPTO_OUTCOME_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&metadata.profile_ref)),
        field("algorithm", molten_preserves_shell::string(metadata.algorithm.as_str())),
        field("purpose", molten_preserves_shell::string(metadata.purpose.as_str())),
        field("generation", molten_preserves_shell::u64_value(metadata.generation)),
        field("signer-public-ref", molten_preserves_shell::string(&metadata.signer_public_ref)),
        field("domain-ref", molten_preserves_shell::string(&metadata.domain_ref)),
        field("payload-ref", molten_preserves_shell::string(&metadata.payload_ref)),
        field("verifier-context-ref", molten_preserves_shell::string(&metadata.verifier_context_ref)),
        field("signature-ref", molten_preserves_shell::string(&metadata.signature_ref)),
        field("signature-bytes", molten_preserves_shell::u64_value(metadata.signature_bytes)),
        field("signature", bytes_value(signature)),
        checks(&[
            "ed25519-signature-public",
            "private-material-excluded",
            "canonical-domain-signed",
        ]),
    ])
}
