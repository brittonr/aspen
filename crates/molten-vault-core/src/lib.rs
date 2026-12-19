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
pub mod lease;
pub mod ledger;
pub mod policy;
pub mod replication;
pub mod threshold;
pub mod tokens;
pub mod uki_attest;

#[cfg(test)]
mod tests;

pub use attest::CONFIDENTIAL_LABEL_SECRET;
pub use attest::MAX_REVEAL_RECEIPTS;
pub use attest::RevealReceiptInput;
pub use attest::RevealReceiptSigningKey;
pub use attest::VAULT_ENCRYPTED_REF_SCHEMA;
pub use attest::VAULT_REVEAL_RECEIPT_SCHEMA;
pub use attest::VaultEncryptedRef;
pub use attest::VaultRevealDecision;
pub use attest::VaultRevealReceipt;
pub use attest::build_encrypted_ref;
pub use attest::build_reveal_receipt;
pub use attest::secret_identity_ref;
pub use attest::sign_reveal_receipt;
pub use attest::verify_reveal_receipt_signature;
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
pub use lease::DueRotationRecord;
pub use lease::IssueLeaseInput;
pub use lease::MAX_ACTIVE_LEASES;
pub use lease::VAULT_LEASE_SCHEMA;
pub use lease::VaultLease;
pub use lease::deterministic_lease_id;
pub use lease::gc_expired_leases;
pub use lease::issue_lease;
pub use lease::revoke_lease;
pub use lease::secrets_due_for_rotation;
pub use lease::validate_lease;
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
pub use replication::DEFAULT_MAX_RETAINED_LOG_ENTRIES;
pub use replication::MAX_PEER_DELTA_ENTRIES;
pub use replication::MAX_TERM_JUMP;
pub use replication::VAULT_PEER_DELTA_SCHEMA;
pub use replication::VAULT_REPLICATION_LOG_SCHEMA;
pub use replication::VAULT_SNAPSHOT_SCHEMA;
pub use replication::VaultLogEntry;
pub use replication::VaultPeerDelta;
pub use replication::VaultReplicationAuthKey;
pub use replication::VaultReplicationCommand;
pub use replication::VaultReplicationState;
pub use replication::VaultSnapshot;
pub use replication::quorum_size;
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
