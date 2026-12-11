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
pub mod tokens;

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
pub use tokens::CAPABILITY_TOKEN_PREFIX;
pub use tokens::CapabilityAuthorityKey;
pub use tokens::CapabilityClaims;
pub use tokens::MAX_CAPABILITY_TOKEN_BYTES;
pub use tokens::VerifiedCapabilityClaims;
pub use tokens::VerifyCapabilityInput;
pub use tokens::issue_capability_token;
pub use tokens::verify_capability_token;
