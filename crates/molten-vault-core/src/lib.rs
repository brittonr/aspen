#![no_std]
#![forbid(unsafe_code)]
//! Pure functional core for Aspen's native envelope-encrypted Vault Authority.
//!
//! Zero filesystem I/O, zero networking, zero ambient clocks, zero ambient randomness, and zero
//! plaintext retention inside replicated catalog state (`SecretCatalog`), `Debug` formatting, or
//! serialized audit, metadata, and receipt representations.

extern crate alloc;

pub mod attest;
mod boot;
pub mod break_glass_recovery {
    pub use crate::emergency::*;
}
pub mod crypto;
#[path = "break_glass_recovery.rs"]
mod emergency;
mod escrow;
pub mod frost_custody {
    pub use crate::escrow::*;
}
#[path = "store_path.rs"]
mod fsguard;
mod hardware;
pub mod identity;
pub mod journal;
pub mod ledger;
pub mod policy;
pub mod replicated;
mod shamir;
pub mod silicon_to_commit {
    pub use crate::hardware::*;
}
pub mod store_path {
    pub use crate::fsguard::*;
}
pub mod threshold {
    pub use crate::shamir::*;
}
pub mod tokens;
pub mod uki_attest {
    pub use crate::boot::*;
}

#[cfg(test)]
mod hardening;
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
pub use break_glass_recovery::AdmittedHardwareRecoveryKey;
pub use break_glass_recovery::BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA;
pub use break_glass_recovery::BREAK_GLASS_LOCAL_CAPABILITY_SCHEMA;
pub use break_glass_recovery::BREAK_GLASS_MAX_RECOVERY_TTL_SECS;
pub use break_glass_recovery::BreakGlassLocalAuditReceipt;
pub use break_glass_recovery::BreakGlassLocalRecoveryMachine;
pub use break_glass_recovery::BreakGlassRecoveryCapability;
pub use break_glass_recovery::BreakGlassRecoveryOutcome;
pub use break_glass_recovery::BreakGlassRecoveryPhase;
pub use break_glass_recovery::BreakGlassRecoveryPorts;
pub use break_glass_recovery::BreakGlassRecoveryProof;
pub use break_glass_recovery::BreakGlassRecoveryRequest;
pub use break_glass_recovery::BreakGlassRecoveryScope;
pub use break_glass_recovery::ConsoleRecoveryChallenge;
pub use break_glass_recovery::HardwareAssertionVerifierPort;
pub use break_glass_recovery::HardwareConsoleAssertionInput;
pub use break_glass_recovery::IssueConsoleChallengeInput;
pub use break_glass_recovery::MAX_ADMITTED_HARDWARE_RECOVERY_KEYS;
pub use break_glass_recovery::MAX_CONSOLE_CHALLENGE_TTL_MS;
pub use break_glass_recovery::MAX_HARDWARE_ASSERTION_SIGNATURE_BYTES;
pub use break_glass_recovery::MAX_PENDING_CONSOLE_CHALLENGES;
pub use break_glass_recovery::MAX_USED_CONSOLE_NONCES;
pub use break_glass_recovery::RecoveryCapabilityKeyPort;
pub use break_glass_recovery::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA;
pub use break_glass_recovery::SealedLocalRecoveryAnchor;
pub use break_glass_recovery::UnwiredHardwareAssertionVerifier;
pub use break_glass_recovery::UnwiredRecoveryCapabilityKeyPort;
pub use break_glass_recovery::verify_break_glass_audit_chain;
pub use frost_custody::CustodyDomainSlot;
pub use frost_custody::DOMAIN_THRESHOLD_KEK_RECEIPT_SCHEMA;
pub use frost_custody::DomainAssignedKekShare;
pub use frost_custody::DomainThresholdKekReceipt;
pub use frost_custody::EphemeralVaultLeaseRequest;
pub use frost_custody::FROST_CRYPTO_NON_CLAIMS;
pub use frost_custody::FROST_ROOT_QUORUM_RECEIPT_SCHEMA;
pub use frost_custody::FrostCryptoNonClaim;
pub use frost_custody::FrostPartialSignatureSubmission;
pub use frost_custody::FrostQuorumVerifierPorts;
pub use frost_custody::FrostRootActionKind;
pub use frost_custody::FrostRootQuorumReceipt;
pub use frost_custody::FrostRootQuorumRequest;
pub use frost_custody::FrostSignatureVerifierPort;
pub use frost_custody::HardwareAttestationEvidence;
pub use frost_custody::HardwareAttestationRootKind;
pub use frost_custody::HardwareAttestationVerifierPort;
pub use frost_custody::MAX_ATTESTATION_AGE_MS;
pub use frost_custody::MAX_ATTESTATION_PAYLOAD_BYTES;
pub use frost_custody::MAX_EPHEMERAL_LEASE_TTL_MS;
pub use frost_custody::MAX_EPHEMERAL_LEASE_TTL_SECS;
pub use frost_custody::MAX_SECONDARY_APPROVERS;
pub use frost_custody::ROOT_CUSTODY_THRESHOLD_K;
pub use frost_custody::ROOT_CUSTODY_TOTAL_N;
pub use frost_custody::RootCustodyDomainPolicy;
pub use frost_custody::SecondaryApproverEnrollment;
pub use frost_custody::UnwiredHardwareAttestationVerifier;
pub use frost_custody::VerifiedHardwareAttestation;
pub use frost_custody::reconstruct_root_kek_two_of_four;
pub use frost_custody::split_root_kek_two_of_four;
pub use frost_custody::validate_ephemeral_vault_lease_request;
pub use frost_custody::verify_frost_root_quorum;
pub use frost_custody::verify_hardware_attestation;
pub use replicated::BreakGlassCustodianAttestation;
pub use replicated::DEFAULT_CUSTODY_COUNT;
pub use replicated::DEFAULT_CUSTODY_THRESHOLD;
pub use replicated::MAX_BREAK_GLASS_RECEIPTS;
pub use replicated::MAX_CUSTODIANS;
pub use replicated::MAX_REVOKED_PRINCIPALS;
pub use replicated::OFFLINE_BREAK_GLASS_SCHEMA;
pub use replicated::OfflineBreakGlassReceipt;
pub use replicated::PrincipalRevocation;
pub use replicated::RegisteredCustodianShare;
pub use replicated::RevealAuthorizationInput;
pub use replicated::ThresholdCustodyPolicy;
pub use replicated::VAULT_STATE_SNAPSHOT_SCHEMA;
pub use replicated::VaultApplyOutcome;
pub use replicated::VaultLogCommand;
pub use replicated::VaultSnapshot;
pub use replicated::VaultStateMachine;
pub use replicated::verify_and_build_break_glass_receipt;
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
pub use store_path::CANONICAL_STORE_PREFIXES;
pub use store_path::CANONICAL_STORE_ROOTS;
pub use store_path::MANTLE_STORE_PREFIX;
pub use store_path::MANTLE_STORE_ROOT;
pub use store_path::MAX_STORE_ENTRY_BYTES;
pub use store_path::NIX_STORE_PREFIX;
pub use store_path::NIX_STORE_ROOT;
pub use store_path::has_control_or_nul;
pub use store_path::is_canonical_store_root_entry;
pub use store_path::is_canonical_store_subpath;
pub use store_path::is_immutable_store_path;
pub use store_path::strip_canonical_store_prefix;
pub use store_path::validate_canonical_store_subpath;
pub use store_path::validate_canonical_store_subpath_under_roots;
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
