#![no_std]
#![forbid(unsafe_code)]
//! Pure functional core for Aspen's native envelope-encrypted Vault Authority.
//!
//! Zero filesystem I/O, zero networking, zero ambient clocks, zero ambient randomness, and zero
//! plaintext retention inside replicated catalog state (`SecretCatalog`), `Debug` formatting, or
//! serialized audit, metadata, and receipt representations.

extern crate alloc;

pub mod attest;
pub mod crypto;
pub mod identity;
pub mod journal;
pub mod ledger;
pub mod policy;
pub mod silicon_to_commit;
pub mod threshold;
pub mod tokens;
pub mod uki_attest;

#[cfg(test)]
mod tests;

pub use attest::CONFIDENTIAL_LABEL_SECRET;
pub use attest::RevealReceiptInput;
pub use attest::VAULT_ENCRYPTED_REF_SCHEMA;
pub use attest::VAULT_REVEAL_RECEIPT_SCHEMA;
pub use attest::VaultEncryptedRef;
pub use attest::VaultRevealDecision;
pub use attest::VaultRevealReceipt;
pub use attest::build_encrypted_ref;
pub use attest::build_reveal_receipt;
pub use attest::secret_identity_ref;
pub use crypto::AEAD_NONCE_BYTES;
pub use crypto::AEAD_TAG_BYTES;
pub use crypto::CLUSTER_KEK_BYTES;
pub use crypto::DEK_BYTES;
pub use crypto::ENVELOPE_ALGORITHM;
pub use crypto::EnvelopeEntropy;
pub use crypto::SealRequest;
pub use crypto::WRAPPED_DEK_BYTES;
pub use crypto::canonical_payload_aad;
pub use crypto::canonical_wrap_aad;
pub use crypto::open_secret;
pub use crypto::seal_secret;
pub use identity::MAX_ACTOR_BYTES;
pub use identity::MAX_REASON_BYTES;
pub use identity::MAX_SLUG_BYTES;
pub use identity::SecretError;
pub use identity::SecretId;
pub use identity::SecretScope;
pub use identity::validate_actor;
pub use identity::validate_reason;
pub use identity::validate_slug;
pub use identity::validate_unit_name;
pub use journal::SecretAuditAction;
pub use journal::SecretAuditEvent;
pub use journal::SecretAuditOutcome;
pub use ledger::AuthorizedFetch;
pub use ledger::FetchAuthorizationInput;
pub use ledger::PutSecretInput;
pub use ledger::SecretCatalog;
pub use policy::ClusterKek;
pub use policy::DEFAULT_LEASE_SECS;
pub use policy::EnvelopeCiphertext;
pub use policy::MAX_ACL_ENTRIES;
pub use policy::MAX_AUDIT_EVENTS;
pub use policy::MAX_LEASE_SECS;
pub use policy::MAX_PLAINTEXT_BYTES;
pub use policy::MAX_SECRETS;
pub use policy::MachineRevocation;
pub use policy::RotationNotification;
pub use policy::SecretAcl;
pub use policy::SecretMetadata;
pub use policy::SecretPlaintext;
pub use policy::SecretRecord;
/// Alias naming [`SecretAcl`] as a policy record for Aspen vault callers.
pub type SecretPolicy = policy::SecretAcl;
pub use silicon_to_commit::BoundSignerEnvelope;
pub use silicon_to_commit::MAX_BOUND_SIGNERS;
pub use silicon_to_commit::MAX_SIGNER_META_BYTES;
pub use silicon_to_commit::SIGNER_BINDING_DOMAIN;
pub use silicon_to_commit::SIGNER_KEY_COMMITMENT_DOMAIN;
pub use silicon_to_commit::SILICON_TO_COMMIT_RECEIPT_SCHEMA;
pub use silicon_to_commit::SealBoundSignerInput;
pub use silicon_to_commit::SignerBindingReceipt;
pub use silicon_to_commit::SignerSuite;
pub use silicon_to_commit::SiliconToCommitFailure;
pub use silicon_to_commit::SiliconToCommitReceipt;
pub use silicon_to_commit::SiliconToCommitUnsealOutcome;
pub use silicon_to_commit::SiliconToCommitUnsealRequest;
pub use silicon_to_commit::UKI_THRESHOLD_STATUS_ENV_KEY;
pub use silicon_to_commit::UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED;
pub use silicon_to_commit::UNSEAL_RECEIPT_DOMAIN;
pub use silicon_to_commit::UkiThresholdStatus;
pub use silicon_to_commit::UnsealedSignerKey;
pub use silicon_to_commit::compute_signer_key_commitment_hex;
pub use silicon_to_commit::seal_bound_signer;
pub use silicon_to_commit::unseal_silicon_to_commit_signers;
pub use silicon_to_commit::verify_silicon_to_commit_receipt;
pub use threshold::KEK_COMMITMENT_DOMAIN;
pub use threshold::KEK_SHARE_PAYLOAD_BYTES;
pub use threshold::KEK_SHARE_SCHEMA;
pub use threshold::KekShare;
pub use threshold::MIN_THRESHOLD_K;
pub use threshold::ThresholdError;
pub use threshold::combine_cluster_kek;
pub use threshold::combine_kek;
pub use threshold::compute_kek_commitment;
pub use threshold::required_split_entropy_bytes;
pub use threshold::split_kek;
pub use tokens::CAPABILITY_TOKEN_PREFIX;
pub use tokens::CapabilityAuthorityKey;
pub use tokens::CapabilityClaims;
pub use tokens::MAX_CAPABILITY_TOKEN_BYTES;
pub use tokens::VerifiedCapabilityClaims;
pub use tokens::VerifyCapabilityInput;
pub use tokens::issue_capability_token;
pub use tokens::verify_capability_token;
pub use uki_attest::ApprovedUkiHash;
pub use uki_attest::ApprovedUkiPolicy;
pub use uki_attest::MAX_APPROVED_UKI_MACHINES;
pub use uki_attest::MAX_APPROVED_UKIS_PER_MACHINE;
pub use uki_attest::UKI_BLAKE3_HEX_LEN;
pub use uki_attest::UkiAttestationDenial;
pub use uki_attest::UkiAttestationOutcome;
