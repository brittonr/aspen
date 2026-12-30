//! Zero-network, zero-Raft local Break-Glass Recovery host adapter (`molten-node-host`).
//!
//! Structural isolation guarantee: `molten-node-host` links ZERO networking crates (`iroh`,
//! `tokio::net`) and ZERO Raft consensus crates.
//!
//! Drives `molten_vault_core::BreakGlassLocalRecoveryMachine` directly, cryptographically verifies
//! the hash-chained audit log via `molten_vault_core::verify_break_glass_audit_chain` AND the
//! minted capability token MAC via `molten_vault_core::verify_capability_token`, and bridges into
//! `molten_capability_authority_core::zero_trust::verify_break_glass_drill_receipt` via the
//! module-private `VaultAuditChainBreakGlassVerifier` to mint the ONLY canonical
//! `molten_capability_authority_core::zero_trust::VerifiedBreakGlassDrillWitness` (zero duplicate
//! witnesses, zero caller-asserted booleans, zero caller-supplied signing keys).
// r[impl molten.authority.threshold_root_and_break_glass_recovery]

use std::io::Write as _;

use cap_fs_ext::OpenOptionsFollowExt as _;
use molten_capability_authority_core::zero_trust::BreakGlassDrillVerifierPort;
pub use molten_capability_authority_core::zero_trust::VerifiedBreakGlassDrillWitness;

/// Filename inside the capability-rooted host state directory holding pending local break-glass
/// audit records queued for delayed `molten/observe/1` reconciliation.
pub const HOST_BREAK_GLASS_PENDING_LOG: &str = "break-glass-pending-observe.log";

/// Must match private `RECOVERY_CAP_KEY_CONTEXT` in
/// `crates/molten-vault-core/src/break_glass_recovery.rs`. Live MAC verification in
/// `tests::host_break_glass_vault_machine_mints_canonical_witness_and_drives_rollout_machine`
/// and `tests::break_glass_recovery_cap_key_context_matches_vault_core_mac` fails immediately on
/// any drift.
pub(crate) const RECOVERY_CAP_KEY_CONTEXT: &str = "aspen.vault.break-glass-local-recovery-cap.v1";

/// Typed fail-closed errors returned by [`HostBreakGlassLocalAdapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostBreakGlassError {
    Vault(String),
    AuthorityWitness(molten_capability_authority_core::zero_trust::ThresholdWitnessError),
    PersistenceFailed(String),
}

impl core::fmt::Display for HostBreakGlassError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Vault(msg) => write!(f, "vault break-glass recovery failed: {msg}"),
            Self::AuthorityWitness(err) => write!(f, "break-glass drill witness admission denied: {err}"),
            Self::PersistenceFailed(msg) => write!(f, "break-glass local audit persistence failed: {msg}"),
        }
    }
}

impl core::error::Error for HostBreakGlassError {}

/// Module-private [`BreakGlassDrillVerifierPort`] backed by
/// `molten_vault_core::verify_break_glass_audit_chain`
/// and `molten_vault_core::verify_capability_token`.
///
/// Kept non-public so external callers can NEVER pass a self-chosen signing key to forge a
/// [`VerifiedBreakGlassDrillWitness`]: production callers MUST go through
/// [`HostBreakGlassLocalAdapter::execute_drill_and_mint_witness`], which derives the MAC key
/// exclusively from a KEK reconstructed against `SealedLocalRecoveryAnchor.kek_commitment_blake3`
/// or unsealed from `BreakGlassRecoveryPorts::recovery_signing_key_port`.
struct VaultAuditChainBreakGlassVerifier<'a> {
    audit_chain: &'a [molten_vault_core::BreakGlassLocalAuditReceipt],
    capability: &'a molten_vault_core::BreakGlassRecoveryCapability,
    capability_signing_key: &'a molten_vault_core::CapabilityAuthorityKey,
}

impl<'a> VaultAuditChainBreakGlassVerifier<'a> {
    #[must_use]
    const fn new(
        audit_chain: &'a [molten_vault_core::BreakGlassLocalAuditReceipt],
        capability: &'a molten_vault_core::BreakGlassRecoveryCapability,
        capability_signing_key: &'a molten_vault_core::CapabilityAuthorityKey,
    ) -> Self {
        Self {
            audit_chain,
            capability,
            capability_signing_key,
        }
    }
}

impl BreakGlassDrillVerifierPort for VaultAuditChainBreakGlassVerifier<'_> {
    fn is_break_glass_verifier_wired(&self) -> bool {
        true
    }

    fn verify_break_glass_drill(
        &self,
        claim: &molten_capability_authority_core::zero_trust::BreakGlassDrillReceiptClaim,
        now_secs: u64,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::ThresholdWitnessError> {
        if self.audit_chain.is_empty() {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("break-glass audit chain is empty"),
            ));
        }
        molten_vault_core::verify_break_glass_audit_chain(self.audit_chain).map_err(|err| {
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(format!(
                "audit chain verification failed: {err}"
            ))
        })?;

        let Some(receipt) =
            self.audit_chain.iter().find(|r| format!("blake3:{}", r.receipt_digest_blake3) == claim.receipt_ref)
        else {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("claimed break-glass receipt_ref not present in verified audit chain"),
            ));
        };

        if receipt.node_id != claim.node_id || receipt.generation != claim.target_generation {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("verified break-glass receipt node_id or generation mismatch"),
            ));
        }
        if receipt.requires_network || receipt.requires_raft_quorum || !receipt.mandatory_kek_rotation_required {
            return Err(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::BreakGlassViolatesOfflineInvariant,
            );
        }
        if receipt.capability_ref != claim.capability_ref || self.capability.capability_ref != claim.capability_ref {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("break-glass capability_ref mismatch between audit receipt and capability"),
            ));
        }
        if self.capability.is_delegable {
            return Err(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::BreakGlassDelegationForbidden,
            );
        }
        if self.capability.node_id != claim.node_id {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("break-glass capability node_id mismatch"),
            ));
        }

        let ttl_ms = self.capability.expires_at_ms.saturating_sub(self.capability.issued_at_ms);
        if ttl_ms == 0 || ttl_ms > molten_vault_core::BREAK_GLASS_MAX_RECOVERY_TTL_SECS.saturating_mul(1_000) {
            return Err(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::BreakGlassTtlExceedsCeiling,
            );
        }

        let verify_now_ms = now_secs.saturating_mul(1_000).max(self.capability.issued_at_ms);
        let expected_secret_id = molten_vault_core::SecretId::new(
            molten_vault_core::SecretScope::Machine(claim.node_id.clone()),
            String::from("break-glass-local-recovery"),
            String::from("capability"),
        )
        .map_err(|err| {
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(format!(
                "invalid break-glass secret id: {err}"
            ))
        })?;
        molten_vault_core::verify_capability_token(&molten_vault_core::VerifyCapabilityInput {
            key: self.capability_signing_key,
            token: &self.capability.token,
            expected_id: &expected_secret_id,
            expected_machine: &claim.node_id,
            expected_unit: "aspen-break-glass-recovery.service",
            now_ms: verify_now_ms,
        })
        .map_err(|err| {
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(format!(
                "capability token verification failed: {err}"
            ))
        })?;

        Ok(())
    }
}

/// Outcome of executing a local zero-network, zero-Raft Break-Glass Local Recovery drill through
/// `molten-vault-core` and minting its canonical `molten-capability-authority-core` drill witness.
#[derive(Debug, Clone)]
pub struct HostBreakGlassDrillExecution {
    pub vault_outcome: molten_vault_core::BreakGlassRecoveryOutcome,
    pub drill_witness: VerifiedBreakGlassDrillWitness,
}

/// Local-only Break-Glass host adapter operating with ZERO network and ZERO Raft consensus quorum.
///
/// Wraps [`BreakGlassLocalRecoveryMachine`] directly, maintains the hash-chained
/// [`BreakGlassLocalAuditReceipt`] log, persists pending reconciliation refs via `cap-std`, and
/// mints canonical `molten-capability-authority-core` [`VerifiedBreakGlassDrillWitness`] proofs.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
#[derive(Debug)]
pub struct HostBreakGlassLocalAdapter {
    anchor: molten_vault_core::SealedLocalRecoveryAnchor,
    machine: molten_vault_core::BreakGlassLocalRecoveryMachine,
    state_dir: Option<cap_std::fs::Dir>,
    audit_chain: Vec<molten_vault_core::BreakGlassLocalAuditReceipt>,
    pending_reconciliation_refs: Vec<String>,
}

impl HostBreakGlassLocalAdapter {
    /// Initialize a local Break-Glass host adapter from a locally sealed public-key-only anchor.
    ///
    /// # Errors
    /// Returns [`HostBreakGlassError::Vault`] if the anchor fails validation.
    pub fn new(
        anchor: molten_vault_core::SealedLocalRecoveryAnchor,
        state_dir: Option<cap_std::fs::Dir>,
    ) -> Result<Self, HostBreakGlassError> {
        let machine = molten_vault_core::BreakGlassLocalRecoveryMachine::new(anchor.clone())
            .map_err(|err| HostBreakGlassError::Vault(err.to_string()))?;
        Ok(Self {
            anchor,
            machine,
            state_dir,
            audit_chain: Vec::new(),
            pending_reconciliation_refs: Vec::new(),
        })
    }

    /// Structural guarantee: this adapter performs zero network I/O.
    #[must_use]
    pub const fn requires_network(&self) -> bool {
        false
    }

    /// Structural guarantee: this adapter requires zero Raft consensus quorum.
    #[must_use]
    pub const fn requires_raft_quorum(&self) -> bool {
        false
    }

    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.anchor.node_id
    }

    #[must_use]
    pub const fn target_generation(&self) -> u64 {
        self.anchor.generation
    }

    #[must_use]
    pub fn audit_chain(&self) -> &[molten_vault_core::BreakGlassLocalAuditReceipt] {
        &self.audit_chain
    }

    #[must_use]
    pub fn pending_reconciliation_refs(&self) -> &[String] {
        &self.pending_reconciliation_refs
    }

    /// Last verified audit receipt digest (`blake3:<hex>`) for hash-chaining the next local
    /// recovery request.
    #[must_use]
    pub fn prev_audit_receipt_ref(&self) -> Option<String> {
        self.audit_chain.last().map(|r| format!("blake3:{}", r.receipt_digest_blake3))
    }

    /// Issue a machine-generated single-use expiring console challenge via
    /// [`BreakGlassLocalRecoveryMachine::issue_console_challenge`].
    ///
    /// # Errors
    /// Returns [`HostBreakGlassError::Vault`] on invalid key/TTY/TTL or pending-challenge cap.
    pub fn issue_console_challenge(
        &mut self,
        input: &molten_vault_core::IssueConsoleChallengeInput<'_>,
    ) -> Result<molten_vault_core::ConsoleRecoveryChallenge, HostBreakGlassError> {
        self.machine
            .issue_console_challenge(input)
            .map_err(|err| HostBreakGlassError::Vault(err.to_string()))
    }

    /// Execute local zero-network, zero-Raft Break-Glass recovery through
    /// [`BreakGlassLocalRecoveryMachine::execute`], verify the resulting hash-chained audit log
    /// and capability MAC, persist the pending reconciliation entry via `cap-std`, and mint the
    /// canonical [`VerifiedBreakGlassDrillWitness`] for `cohort_id`.
    ///
    /// # Errors
    /// Returns [`HostBreakGlassError`] fail-closed on vault recovery denial, tampered audit chain,
    /// invalid capability MAC, witness denial, or persistence failure.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn execute_drill_and_mint_witness(
        &mut self,
        cohort_id: &str,
        request: &molten_vault_core::BreakGlassRecoveryRequest,
        ports: &molten_vault_core::BreakGlassRecoveryPorts<'_>,
        now_secs: u64,
    ) -> Result<HostBreakGlassDrillExecution, HostBreakGlassError> {
        let outcome =
            self.machine.execute(request, ports).map_err(|err| HostBreakGlassError::Vault(err.to_string()))?;

        let signing_key = derive_verification_key(&outcome, &self.anchor, ports)?;
        let mut candidate_chain = self.audit_chain.clone();
        candidate_chain.push(outcome.audit_receipt.clone());

        let receipt_ref = format!("blake3:{}", outcome.audit_receipt.receipt_digest_blake3);
        let ttl_secs = outcome.capability.expires_at_ms.saturating_sub(outcome.capability.issued_at_ms) / 1_000;
        let claim = molten_capability_authority_core::zero_trust::BreakGlassDrillReceiptClaim {
            node_id: outcome.audit_receipt.node_id.clone(),
            cohort_id: cohort_id.to_owned(),
            target_generation: outcome.audit_receipt.generation,
            receipt_ref: receipt_ref.clone(),
            capability_ref: outcome.capability.capability_ref.clone(),
            recovery_method: outcome.audit_receipt.recovery_method.clone(),
            requires_network: outcome.audit_receipt.requires_network,
            requires_raft_quorum: outcome.audit_receipt.requires_raft_quorum,
            is_delegable: outcome.capability.is_delegable,
            ttl_secs,
            mandatory_kek_rotation_required: outcome.audit_receipt.mandatory_kek_rotation_required,
            recorded_at_secs: outcome.audit_receipt.recorded_at_ms / 1_000,
        };
        let verifier = VaultAuditChainBreakGlassVerifier::new(&candidate_chain, &outcome.capability, &signing_key);
        let drill_witness =
            molten_capability_authority_core::zero_trust::verify_break_glass_drill_receipt(&claim, &verifier, now_secs)
                .map_err(HostBreakGlassError::AuthorityWitness)?;

        self.append_pending_reconciliation_line(&drill_witness, &outcome.audit_receipt.recovery_method)?;
        self.audit_chain = candidate_chain;
        self.pending_reconciliation_refs.push(receipt_ref);

        Ok(HostBreakGlassDrillExecution {
            vault_outcome: outcome,
            drill_witness,
        })
    }

    /// Test-only helper exercising tampered audit chains and wrong capability MAC keys directly
    /// against `VaultAuditChainBreakGlassVerifier`.
    ///
    /// Strictly `#[cfg(test)] pub(crate)`: production callers MUST NEVER supply an arbitrary
    /// `CapabilityAuthorityKey` to mint a [`VerifiedBreakGlassDrillWitness`]; only
    /// [`Self::execute_drill_and_mint_witness`] (deriving the key from a commitment-verified
    /// reconstructed KEK or `RecoveryCapabilityKeyPort`) can mint in production.
    #[cfg(test)]
    pub(crate) fn verify_audit_chain_and_mint_witness_for_test(
        cohort_id: &str,
        audit_chain: &[molten_vault_core::BreakGlassLocalAuditReceipt],
        capability: &molten_vault_core::BreakGlassRecoveryCapability,
        capability_signing_key: &molten_vault_core::CapabilityAuthorityKey,
        now_secs: u64,
    ) -> Result<VerifiedBreakGlassDrillWitness, HostBreakGlassError> {
        let Some(latest) = audit_chain.last() else {
            return Err(HostBreakGlassError::AuthorityWitness(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(String::from(
                    "break-glass audit chain is empty",
                )),
            ));
        };
        let ttl_secs = capability.expires_at_ms.saturating_sub(capability.issued_at_ms) / 1_000;
        let claim = molten_capability_authority_core::zero_trust::BreakGlassDrillReceiptClaim {
            node_id: latest.node_id.clone(),
            cohort_id: cohort_id.to_owned(),
            target_generation: latest.generation,
            receipt_ref: format!("blake3:{}", latest.receipt_digest_blake3),
            capability_ref: capability.capability_ref.clone(),
            recovery_method: latest.recovery_method.clone(),
            requires_network: latest.requires_network,
            requires_raft_quorum: latest.requires_raft_quorum,
            is_delegable: capability.is_delegable,
            ttl_secs,
            mandatory_kek_rotation_required: latest.mandatory_kek_rotation_required,
            recorded_at_secs: latest.recorded_at_ms / 1_000,
        };
        let verifier = VaultAuditChainBreakGlassVerifier::new(audit_chain, capability, capability_signing_key);
        molten_capability_authority_core::zero_trust::verify_break_glass_drill_receipt(&claim, &verifier, now_secs)
            .map_err(HostBreakGlassError::AuthorityWitness)
    }

    /// Drain queued local break-glass audit refs after network connectivity returns and
    /// `molten/observe/1` reconciliation succeeds.
    pub fn drain_reconciled_refs(&mut self) -> Vec<String> {
        core::mem::take(&mut self.pending_reconciliation_refs)
    }

    fn append_pending_reconciliation_line(
        &self,
        witness: &VerifiedBreakGlassDrillWitness,
        recovery_method: &str,
    ) -> Result<(), HostBreakGlassError> {
        let Some(dir) = &self.state_dir else {
            return Ok(());
        };
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.create(true).append(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = dir
            .open_with(HOST_BREAK_GLASS_PENDING_LOG, &opts)
            .map_err(|err| HostBreakGlassError::PersistenceFailed(err.to_string()))?;
        writeln!(
            file,
            "node={} cohort={} gen={} kind={} audit={} witness={}",
            witness.node_id(),
            witness.cohort_id(),
            witness.target_generation(),
            recovery_method,
            witness.receipt_ref(),
            witness.witness_ref()
        )
        .map_err(|err| HostBreakGlassError::PersistenceFailed(err.to_string()))?;
        file.sync_all().map_err(|err| HostBreakGlassError::PersistenceFailed(err.to_string()))?;
        Ok(())
    }
}

fn derive_verification_key(
    outcome: &molten_vault_core::BreakGlassRecoveryOutcome,
    anchor: &molten_vault_core::SealedLocalRecoveryAnchor,
    ports: &molten_vault_core::BreakGlassRecoveryPorts<'_>,
) -> Result<molten_vault_core::CapabilityAuthorityKey, HostBreakGlassError> {
    if let Some(kek) = &outcome.recovered_kek {
        return Ok(molten_vault_core::CapabilityAuthorityKey::from_bytes(
            molten_preserves_core::kamacite_v2::domain_blake3_bytes(RECOVERY_CAP_KEY_CONTEXT, kek.as_bytes()),
        ));
    }
    ports
        .recovery_signing_key_port
        .unseal_local_recovery_signing_key(&anchor.node_id, anchor.generation)
        .map_err(|err| HostBreakGlassError::Vault(err.to_string()))
}
