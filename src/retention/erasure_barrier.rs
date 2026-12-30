//! First-class cryptographic-erasure barrier and cluster-wide unpin clearance
//! coordinator for `EncryptedScopeEnvelope` ciphertext objects.
//!
//! Composes with `content_replication` `protected_form` verification and
//! `retention` remote clearance so forgotten ciphertext digests are:
//! 1. Immediately refused on sync/replication transfer and envelope verification, defeating
//!    stale-peer resurrection.
//! 2. Unpinned and cleared cluster-wide via a canonical Preserves clearance plan.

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

    /// Monotonically advance the cryptographic-erasure barrier for `scope_id`.
    ///
    /// Refuses generation regressions fail-closed and union-accumulates both
    /// `punctured_slots` and `erased_ciphertext_digests` so a forgotten digest
    /// or punctured key slot can never be reinstated.
    pub fn advance_barrier(
        &mut self,
        scope_id: &str,
        next_generation: u64,
        punctured_slots: &[u32],
        newly_erased_digests: &[String],
    ) -> crate::failures::Result<ErasureBarrierRecord> {
        validate_scope_id(scope_id)?;
        for digest in newly_erased_digests {
            crate::codec::validate_content_ref(digest)?;
        }

        let mut merged_slots = std::collections::BTreeSet::new();
        let mut merged_digests = std::collections::BTreeSet::new();
        if let Some(existing) = self.barriers.get(scope_id) {
            if next_generation < existing.eligibility_generation {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "erasure-barrier-generation-regression: scope={scope_id} current={} requested={next_generation}",
                    existing.eligibility_generation
                )));
            }
            merged_slots.extend(existing.punctured_slots.iter().copied());
            merged_digests.extend(existing.erased_ciphertext_digests.iter().cloned());
        }
        merged_slots.extend(punctured_slots.iter().copied());
        merged_digests.extend(newly_erased_digests.iter().cloned());

        if merged_slots.len() > MAX_BARRIER_ITEMS || merged_digests.len() > MAX_BARRIER_ITEMS {
            return Err(crate::failures::Failure::invalid_harness("erasure barrier item count exceeds safety bound"));
        }

        let value = crate::codec::record("retention-erasure-barrier-v1", vec![
            crate::codec::string(ERASURE_BARRIER_SCHEMA),
            crate::codec::record("scope", vec![crate::codec::string(scope_id)]),
            crate::codec::record("eligibility-generation", vec![crate::codec::u64_value(next_generation)]),
            crate::codec::record("punctured-slots", vec![crate::codec::sequence(
                merged_slots.iter().map(|slot| crate::codec::u64_value(u64::from(*slot))).collect(),
            )]),
            crate::codec::record("erased-ciphertext-digests", vec![crate::codec::sequence(
                merged_digests.iter().map(crate::codec::string).collect(),
            )]),
        ]);
        let barrier_ref = crate::codec::canonical_hash(&value)?;

        let record = ErasureBarrierRecord {
            scope_id: scope_id.to_owned(),
            eligibility_generation: next_generation,
            punctured_slots: merged_slots,
            erased_ciphertext_digests: merged_digests.clone(),
            barrier_ref,
            value,
        };
        self.all_erased_digests.extend(merged_digests);
        self.barriers.insert(scope_id.to_owned(), record.clone());
        Ok(record)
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

    /// Generate a canonical cluster-wide unpin/purge plan across `peers` for all
    /// forgotten ciphertext digests recorded under `scope_id`.
    pub fn plan_cluster_unpin(
        &self,
        scope_id: &str,
        peers: &[String],
        authority_ref: &str,
    ) -> crate::failures::Result<ErasureClearancePlan> {
        validate_scope_id(scope_id)?;
        crate::codec::validate_content_ref(authority_ref)?;
        if peers.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(
                "cluster unpin clearance plan requires at least one peer",
            ));
        }
        let barrier = self.barriers.get(scope_id).ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!("no active erasure barrier exists for scope {scope_id}"))
        })?;
        let mut sorted_peers = std::collections::BTreeSet::new();
        for peer in peers {
            if peer.trim().is_empty() {
                return Err(crate::failures::Failure::invalid_harness("cluster unpin peer id must be non-empty"));
            }
            sorted_peers.insert(peer.clone());
        }

        const MAX_ERASURE_UNPIN_TARGETS: usize = 65_536;
        let target_count = sorted_peers.len().saturating_mul(barrier.erased_ciphertext_digests.len());
        if target_count > MAX_ERASURE_UNPIN_TARGETS {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "cluster unpin clearance plan target count {target_count} exceeds bound {MAX_ERASURE_UNPIN_TARGETS}"
            )));
        }
        let mut unpin_targets = Vec::with_capacity(target_count);
        for peer_id in &sorted_peers {
            for digest in &barrier.erased_ciphertext_digests {
                let tombstone_value = crate::codec::record("retention-erasure-tombstone-v1", vec![
                    crate::codec::string(scope_id),
                    crate::codec::string(peer_id),
                    crate::codec::string(digest),
                    crate::codec::u64_value(barrier.eligibility_generation),
                    crate::codec::string(&barrier.barrier_ref),
                ]);
                let tombstone_ref = crate::codec::canonical_hash(&tombstone_value)?;
                unpin_targets.push(ErasureUnpinTarget {
                    peer_id: peer_id.clone(),
                    ciphertext_digest: digest.clone(),
                    tombstone_ref,
                });
            }
        }
        unpin_targets.sort();

        let target_values = unpin_targets
            .iter()
            .map(|target| {
                crate::codec::record("unpin-target", vec![
                    crate::codec::string(&target.peer_id),
                    crate::codec::string(&target.ciphertext_digest),
                    crate::codec::string(&target.tombstone_ref),
                ])
            })
            .collect();

        let value = crate::codec::record("retention-erasure-clearance-plan-v1", vec![
            crate::codec::string(ERASURE_CLEARANCE_PLAN_SCHEMA),
            crate::codec::record("scope", vec![crate::codec::string(scope_id)]),
            crate::codec::record("barrier-ref", vec![crate::codec::string(&barrier.barrier_ref)]),
            crate::codec::record("eligibility-generation", vec![crate::codec::u64_value(
                barrier.eligibility_generation,
            )]),
            crate::codec::record("authority-ref", vec![crate::codec::string(authority_ref)]),
            crate::codec::record("unpin-targets", vec![crate::codec::sequence(target_values)]),
        ]);
        let plan_ref = crate::codec::canonical_hash(&value)?;

        Ok(ErasureClearancePlan {
            scope_id: scope_id.to_owned(),
            barrier_ref: barrier.barrier_ref.clone(),
            eligibility_generation: barrier.eligibility_generation,
            authority_ref: authority_ref.to_owned(),
            unpin_targets,
            plan_ref,
            value,
        })
    }

    /// Record that `peer_id` has completed unpinning & physical deletion of
    /// `ciphertext_digest`.
    pub fn record_peer_unpinned(&mut self, peer_id: &str, ciphertext_digest: &str) -> crate::failures::Result<()> {
        if peer_id.trim().is_empty() {
            return Err(crate::failures::Failure::invalid_harness("peer id must be non-empty"));
        }
        crate::codec::validate_content_ref(ciphertext_digest)?;
        if !self.all_erased_digests.contains(ciphertext_digest) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "cannot record clearance for non-erased digest {ciphertext_digest}"
            )));
        }
        self.cleared_peer_digests.insert((peer_id.to_owned(), ciphertext_digest.to_owned()));
        Ok(())
    }

    /// True when every `(peer_id, ciphertext_digest)` target in `plan` has been
    /// recorded as unpinned and physically cleared.
    pub fn is_plan_cleared(&self, plan: &ErasureClearancePlan) -> bool {
        !plan.unpin_targets.is_empty()
            && plan.unpin_targets.iter().all(|target| {
                self.cleared_peer_digests.contains(&(target.peer_id.clone(), target.ciphertext_digest.clone()))
            })
    }
}

fn validate_scope_id(scope_id: &str) -> crate::failures::Result<()> {
    if scope_id.trim().is_empty() || scope_id.len() > 256 || scope_id.contains('\n') || scope_id.contains('\0') {
        return Err(crate::failures::Failure::invalid_harness(
            "erasure barrier scope_id must be 1..=256 single-line chars",
        ));
    }
    Ok(())
}
