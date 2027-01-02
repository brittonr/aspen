//! First-class cryptographic-erasure barrier and cluster-wide unpin clearance
//! coordinator for `EncryptedScopeEnvelope` ciphertext objects.
//!
//! Composes with `content_replication` `protected_form` verification and
//! `retention` remote clearance so forgotten ciphertext digests are:
//! 1. Immediately refused on sync/replication transfer and envelope verification, defeating
//!    stale-peer resurrection.
//! 2. Unpinned and cleared cluster-wide via a canonical Preserves clearance plan.

mod flow;

pub use self::flow::*;

/// Canonical `protected_form` tag for scope-encrypted Mneme/Molten ciphertext blobs.
pub const PROTECTED_FORM_ENCRYPTED_SCOPE_ENVELOPE: &str = "EncryptedScopeEnvelope";

/// Canonical schema identifier for `<encrypted-scope-envelope-v1 ...>`.
pub const ENCRYPTED_SCOPE_ENVELOPE_SCHEMA: &str = "molten.retention.encrypted-scope-envelope.v1";

/// Canonical schema identifier for `<retention-erasure-barrier-v1 ...>`.
pub const ERASURE_BARRIER_SCHEMA: &str = "molten.retention.erasure-barrier.v1";

/// Canonical schema identifier for `<retention-erasure-clearance-plan-v1 ...>`.
pub const ERASURE_CLEARANCE_PLAN_SCHEMA: &str = "molten.retention.erasure-clearance-plan.v1";

const MAX_BARRIER_ITEMS: usize = 65_536;

/// Typed `protected_form` classification verified at replication and retention boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProtectedForm {
    /// Legacy opaque protected payload without scope-envelope metadata.
    OpaqueProtected,
    /// Per-scope hierarchical key-tree (GGM) encrypted ciphertext envelope.
    EncryptedScopeEnvelope(EncryptedScopeEnvelope),
}

impl ProtectedForm {
    /// Canonical `protected_form` tag string.
    pub const fn tag(&self) -> &'static str {
        match self {
            Self::OpaqueProtected => "OpaqueProtected",
            Self::EncryptedScopeEnvelope(_) => PROTECTED_FORM_ENCRYPTED_SCOPE_ENVELOPE,
        }
    }
}

/// Ciphertext envelope metadata binding a replicated blob to a scope, its GGM
/// key-tree slot, and the `eligibility_generation` at encryption time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedScopeEnvelope {
    pub scope_id: String,
    pub ciphertext_digest: String,
    pub eligibility_generation: u64,
    pub key_tree_slot: u32,
    pub key_tree_root_ref: String,
}

impl EncryptedScopeEnvelope {
    /// Validate field invariants fail-closed.
    pub fn validate(&self) -> crate::failures::Result<()> {
        validate_scope_id(&self.scope_id)?;
        crate::codec::validate_content_ref(&self.ciphertext_digest)?;
        crate::codec::validate_content_ref(&self.key_tree_root_ref)?;
        Ok(())
    }

    /// Encode this envelope into its canonical Preserves record and BLAKE3 ref.
    pub fn canonical_preserves(&self) -> crate::failures::Result<(String, preserves::IOValue)> {
        self.validate()?;
        let value = crate::codec::record("encrypted-scope-envelope-v1", vec![
            crate::codec::string(ENCRYPTED_SCOPE_ENVELOPE_SCHEMA),
            crate::codec::record("protected-form", vec![crate::codec::string(PROTECTED_FORM_ENCRYPTED_SCOPE_ENVELOPE)]),
            crate::codec::record("scope", vec![crate::codec::string(&self.scope_id)]),
            crate::codec::record("ciphertext-digest", vec![crate::codec::string(&self.ciphertext_digest)]),
            crate::codec::record("eligibility-generation", vec![crate::codec::u64_value(self.eligibility_generation)]),
            crate::codec::record("key-tree-slot", vec![crate::codec::u64_value(u64::from(self.key_tree_slot))]),
            crate::codec::record("key-tree-root-ref", vec![crate::codec::string(&self.key_tree_root_ref)]),
        ]);
        let envelope_ref = crate::codec::canonical_hash(&value)?;
        Ok((envelope_ref, value))
    }
}

/// Monotonic cryptographic-erasure barrier for a single scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureBarrierRecord {
    pub scope_id: String,
    pub eligibility_generation: u64,
    pub punctured_slots: std::collections::BTreeSet<u32>,
    pub erased_ciphertext_digests: std::collections::BTreeSet<String>,
    pub barrier_ref: String,
    pub value: preserves::IOValue,
}

/// One cluster-wide peer unpin/purge directive emitted after cryptographic erasure.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ErasureUnpinTarget {
    pub peer_id: String,
    pub ciphertext_digest: String,
    pub tombstone_ref: String,
}

/// Canonical cluster-wide unpin and physical clearance plan for forgotten ciphertexts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureClearancePlan {
    pub scope_id: String,
    pub barrier_ref: String,
    pub eligibility_generation: u64,
    pub authority_ref: String,
    pub unpin_targets: Vec<ErasureUnpinTarget>,
    pub plan_ref: String,
    pub value: preserves::IOValue,
}

/// In-memory cryptographic-erasure barrier coordinator shared between
/// `content_replication` and `retention` remote clearance.
#[derive(Debug, Clone, Default)]
pub struct ErasureBarrierCoordinator {
    barriers: std::collections::BTreeMap<String, ErasureBarrierRecord>,
    all_erased_digests: std::collections::BTreeSet<String>,
    cleared_peer_digests: std::collections::BTreeSet<(String, String)>,
}

impl ErasureBarrierCoordinator {
    /// Construct an empty coordinator with no active erasure barriers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Fetch the current barrier record for `scope_id`, if any.
    pub fn barrier_for(&self, scope_id: &str) -> Option<&ErasureBarrierRecord> {
        self.barriers.get(scope_id)
    }

    /// True if `ciphertext_digest` has been erased under ANY scope barrier.
    pub fn is_digest_erased(&self, ciphertext_digest: &str) -> bool {
        self.all_erased_digests.contains(ciphertext_digest)
    }

    /// Fail-closed check refusing any erased ciphertext digest on sync/pin/verify,
    /// even if a peer strips or alters envelope metadata.
    pub fn verify_digest_not_erased(&self, ciphertext_digest: &str) -> crate::failures::Result<()> {
        crate::codec::validate_content_ref(ciphertext_digest)?;
        if self.all_erased_digests.contains(ciphertext_digest) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "erasure-barrier-forgotten-digest: ciphertext {ciphertext_digest} is permanently erased"
            )));
        }
        Ok(())
    }

    /// Fail-closed verification hook for `ProtectedForm::EncryptedScopeEnvelope`.
    ///
    /// Rejects:
    /// - Any ciphertext digest erased under any scope (defeating scope-relabeling resurrection).
    /// - Any envelope referencing a punctured GGM key-tree slot.
    /// - Any envelope whose `eligibility_generation` predates the scope's active barrier.
    pub fn verify_envelope(&self, envelope: &EncryptedScopeEnvelope) -> crate::failures::Result<()> {
        envelope.validate()?;
        self.verify_digest_not_erased(&envelope.ciphertext_digest)?;
        if let Some(barrier) = self.barriers.get(&envelope.scope_id) {
            if barrier.punctured_slots.contains(&envelope.key_tree_slot) {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "erasure-barrier-punctured-key-slot: scope={} slot={}",
                    envelope.scope_id, envelope.key_tree_slot
                )));
            }
            if envelope.eligibility_generation < barrier.eligibility_generation {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "erasure-barrier-stale-generation: scope={} envelope_gen={} barrier_gen={}",
                    envelope.scope_id, envelope.eligibility_generation, barrier.eligibility_generation
                )));
            }
        }
        Ok(())
    }
}

fn validate_scope_id(scope_id: &str) -> crate::failures::Result<()> {
    let is_invalid_len = scope_id.trim().is_empty() || scope_id.len() > 256;
    let has_control = scope_id.contains('\n') || scope_id.contains('\0');
    if is_invalid_len || has_control {
        return Err(crate::failures::Failure::invalid_harness(
            "erasure barrier scope_id must be 1..=256 single-line chars",
        ));
    }
    Ok(())
}
