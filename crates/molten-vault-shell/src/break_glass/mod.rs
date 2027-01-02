//! Zero-network, zero-Raft local console Break-Glass Recovery runner for `aspen-vault`.
//!
//! Structural isolation invariant: this module imports ZERO networking (`iroh`, `hyper`,
//! `tokio::net`) and ZERO Raft consensus crates. It reads only locally sealed public-key-only
//! anchor & Shamir share files (rejecting symlinks and immutable store paths) and appends
//! hash-chained [`molten_vault_core::BreakGlassLocalAuditReceipt`] entries atomically to
//! `<state_dir>/break-glass-audit.jsonl` for delayed reconciliation onto `molten/observe/1`.

#[path = "fsio.rs"]
mod fsio;
#[path = "params.rs"]
mod params;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use params::ConsoleChallengeRequest;
pub use params::LocalHardwareKeyRecoveryInput;
pub use params::LocalOfflineShareRecoveryInput;

/// Filename of the locally sealed public-key-only recovery anchor inside a vault state directory.
pub const LOCAL_RECOVERY_ANCHOR_FILENAME: &str = "break-glass-anchor.json";
/// Filename of the tamper-evident hash-chained local break-glass audit log.
pub const BREAK_GLASS_AUDIT_LOG_FILENAME: &str = "break-glass-audit.jsonl";

const MAX_LOCAL_ANCHOR_BYTES: u64 = 65_536;
const MAX_BREAK_GLASS_AUDIT_LOG_BYTES: u64 = 1_048_576;
const MAX_BREAK_GLASS_AUDIT_RECEIPTS: usize = 4_096;

/// Local-only Break-Glass Recovery runner operating with ZERO network and ZERO Raft quorum.
#[derive(Clone, Debug)]
pub struct LocalBreakGlassRunner {
    state_dir: std::path::PathBuf,
    active_machine: Option<molten_vault_core::BreakGlassLocalRecoveryMachine>,
}

impl LocalBreakGlassRunner {
    /// Bind a local break-glass runner to `state_dir` (refusing immutable store paths).
    ///
    /// # Errors
    /// Returns a diagnostic if `state_dir` lies under `/nix/store` or `/mantle/store`.
    pub fn new(state_dir: std::path::PathBuf) -> Result<Self, String> {
        crate::persist::reject_immutable_store_path(&state_dir, "break-glass state directory")?;
        Ok(Self {
            state_dir,
            active_machine: None,
        })
    }

    /// Structural guarantee: this runner performs zero network I/O.
    #[must_use]
    pub const fn requires_network(&self) -> bool {
        false
    }

    /// Structural guarantee: this runner requires zero Raft consensus quorum.
    #[must_use]
    pub const fn requires_raft_quorum(&self) -> bool {
        false
    }

    /// Persist a validated public-key-only [`SealedLocalRecoveryAnchor`] to
    /// `<state_dir>/break-glass-anchor.json` with restrictive `0600` permissions on Unix.
    ///
    /// # Errors
    /// Returns a diagnostic if validation or atomic persistence fails.
    pub fn write_anchor(
        &mut self,
        anchor: &molten_vault_core::SealedLocalRecoveryAnchor,
    ) -> Result<std::path::PathBuf, String> {
        anchor.validate().map_err(|err| format!("invalid local recovery anchor: {err}"))?;
        let path = self.state_dir.join(LOCAL_RECOVERY_ANCHOR_FILENAME);
        crate::persist::reject_immutable_store_path(&path, "local recovery anchor file")?;
        let mut payload = serde_json::to_vec_pretty(anchor)
            .map_err(|err| format!("failed to serialize local recovery anchor: {err}"))?;
        payload.push(b'\n');
        fsio::write_private_file(&path, &payload)?;
        self.active_machine = None;
        Ok(path)
    }

    /// Load and validate `<state_dir>/break-glass-anchor.json` (refusing symlinks and immutable
    /// store paths).
    ///
    /// # Errors
    /// Returns a diagnostic if the anchor is missing, oversized, symlinked, or invalid.
    pub fn load_anchor(&self) -> Result<molten_vault_core::SealedLocalRecoveryAnchor, String> {
        let path = self.state_dir.join(LOCAL_RECOVERY_ANCHOR_FILENAME);
        crate::persist::reject_immutable_store_path(&path, "local recovery anchor file")?;
        let raw = crate::persist::read_bounded_regular_file(&path, MAX_LOCAL_ANCHOR_BYTES)
            .map_err(|err| format!("cannot read local recovery anchor: {err}"))?;
        let anchor: molten_vault_core::SealedLocalRecoveryAnchor = serde_json::from_slice(&raw)
            .map_err(|err| format!("invalid local recovery anchor JSON {}: {err}", path.display()))?;
        anchor.validate().map_err(|err| format!("local recovery anchor failed validation: {err}"))?;
        Ok(anchor)
    }

    /// Issue a single-use, expiring console challenge backed by OS CSPRNG entropy
    /// ([`crate::OsSecretRng`]).
    ///
    /// # Errors
    /// Returns a diagnostic if anchor loading, OS randomness, or challenge validation fails.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn issue_console_challenge(
        &mut self,
        request: ConsoleChallengeRequest<'_>,
    ) -> Result<molten_vault_core::ConsoleRecoveryChallenge, String> {
        self.issue_console_challenge_with(request, &crate::OsSecretRng)
    }

    /// Issue a single-use, expiring console challenge using an injected [`crate::VaultRng`] port.
    ///
    /// # Errors
    /// Returns a diagnostic if anchor loading, randomness, or challenge validation fails.
    pub fn issue_console_challenge_with(
        &mut self,
        request: ConsoleChallengeRequest<'_>,
        rng: &dyn crate::VaultRng,
    ) -> Result<molten_vault_core::ConsoleRecoveryChallenge, String> {
        let mut entropy = [0_u8; 32];
        rng.fill_bytes(&mut entropy)
            .map_err(|_| String::from("failed to generate console challenge entropy"))?;
        let machine = self.ensure_machine()?;
        machine
            .issue_console_challenge(&molten_vault_core::IssueConsoleChallengeInput {
                key_id: request.key_id,
                local_console_tty: request.local_console_tty,
                entropy,
                now_ms: request.now_ms,
                ttl_ms: request.ttl_ms,
            })
            .map_err(|err| format!("failed to issue console recovery challenge: {err}"))
    }

    /// Execute offline `2-of-4` Shamir KEK reconstruction at the local console with ZERO network
    /// and ZERO Raft quorum, minting a `<= 15m` single-node recovery capability and appending a
    /// tamper-evident local audit receipt.
    ///
    /// # Errors
    /// Returns a diagnostic if anchor loading, share loading, quorum verification, TTL bounds, or
    /// audit log persistence fails.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn execute_offline_share_recovery(
        &mut self,
        input: &LocalOfflineShareRecoveryInput,
    ) -> Result<molten_vault_core::BreakGlassRecoveryOutcome, String> {
        let prev_ref = self.last_verified_audit_digest_ref()?;
        let mut shares = Vec::with_capacity(input.share_files.len());
        for (domain_slot, path) in &input.share_files {
            let share = crate::persist::load_kek_share_file(path)?;
            shares.push(molten_vault_core::DomainAssignedKekShare {
                domain_slot: *domain_slot,
                share,
            });
        }
        let request = molten_vault_core::BreakGlassRecoveryRequest {
            actor: input.actor.clone(),
            reason: input.reason.clone(),
            requested_scopes: input.scopes.clone(),
            requested_ttl_secs: input.ttl_secs,
            is_delegation_requested: false,
            prev_audit_receipt_ref: prev_ref,
            now_ms: input.now_ms,
            proof: molten_vault_core::BreakGlassRecoveryProof::OfflineTwoOfFourShares { shares },
        };
        let machine = self.ensure_machine()?;
        let outcome = machine
            .execute(&request, &molten_vault_core::BreakGlassRecoveryPorts::fail_closed_unwired())
            .map_err(|err| format!("offline 2-of-4 break-glass recovery denied: {err}"))?;
        self.append_audit_receipt(&outcome.audit_receipt)?;
        debug_assert!(!outcome.audit_receipt.receipt_digest_blake3.is_empty());
        debug_assert!(outcome.audit_receipt.pending_observe_reconciliation);
        Ok(outcome)
    }

    /// Execute asymmetric physical hardware-key console recovery with ZERO network and ZERO Raft
    /// quorum using a challenge issued by [`Self::issue_console_challenge`].
    ///
    /// Fails closed if `ports` are unwired, non-asymmetric, or if the challenge is unknown,
    /// expired, or replayed.
    ///
    /// # Errors
    /// Returns a diagnostic if anchor loading, console TTY check, single-use challenge check,
    /// hardware assertion verification, TTL bounds, or audit log persistence fails.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn execute_hardware_key_console_recovery(
        &mut self,
        input: &LocalHardwareKeyRecoveryInput,
        ports: &molten_vault_core::BreakGlassRecoveryPorts<'_>,
    ) -> Result<molten_vault_core::BreakGlassRecoveryOutcome, String> {
        let prev_ref = self.last_verified_audit_digest_ref()?;
        let request = molten_vault_core::BreakGlassRecoveryRequest {
            actor: input.actor.clone(),
            reason: input.reason.clone(),
            requested_scopes: input.scopes.clone(),
            requested_ttl_secs: input.ttl_secs,
            is_delegation_requested: false,
            prev_audit_receipt_ref: prev_ref,
            now_ms: input.now_ms,
            proof: molten_vault_core::BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
                key_id: input.key_id.clone(),
                root_kind: input.root_kind,
                local_console_tty: input.local_console_tty.clone(),
                challenge_nonce_hex: input.challenge_nonce_hex.clone(),
                signature_bytes: input.signature_bytes.clone(),
            },
        };
        let machine = self.ensure_machine()?;
        let outcome = machine
            .execute(&request, ports)
            .map_err(|err| format!("hardware-key console break-glass recovery denied: {err}"))?;
        self.append_audit_receipt(&outcome.audit_receipt)?;
        debug_assert!(!outcome.audit_receipt.receipt_digest_blake3.is_empty());
        debug_assert!(outcome.audit_receipt.pending_observe_reconciliation);
        Ok(outcome)
    }

    /// Load and cryptographically verify the entire local break-glass hash-chained audit log.
    ///
    /// # Errors
    /// Returns a diagnostic if the log is corrupted, symlinked, tampered, or has broken linkage.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn load_and_verify_audit_log(&self) -> Result<Vec<molten_vault_core::BreakGlassLocalAuditReceipt>, String> {
        let path = self.state_dir.join(BREAK_GLASS_AUDIT_LOG_FILENAME);
        if !path.exists() {
            return Ok(Vec::new());
        }
        crate::persist::reject_immutable_store_path(&path, "break-glass audit log")?;
        let raw = crate::persist::read_bounded_regular_file(&path, MAX_BREAK_GLASS_AUDIT_LOG_BYTES)
            .map_err(|err| format!("cannot read break-glass audit log: {err}"))?;
        let text = String::from_utf8(raw).map_err(|err| format!("break-glass audit log is not UTF-8: {err}"))?;
        let mut receipts = Vec::new();
        for (line_idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if receipts.len() >= MAX_BREAK_GLASS_AUDIT_RECEIPTS {
                return Err(format!("break-glass audit log exceeds maximum {MAX_BREAK_GLASS_AUDIT_RECEIPTS} receipts"));
            }
            let receipt: molten_vault_core::BreakGlassLocalAuditReceipt = serde_json::from_str(trimmed)
                .map_err(|err| format!("invalid break-glass audit line {}: {err}", line_idx.saturating_add(1)))?;
            receipts.push(receipt);
        }
        molten_vault_core::verify_break_glass_audit_chain(&receipts)
            .map_err(|err| format!("break-glass audit chain verification failed: {err}"))?;
        debug_assert!(receipts.len() <= MAX_BREAK_GLASS_AUDIT_RECEIPTS);
        debug_assert!(receipts.iter().all(|r| !r.receipt_digest_blake3.is_empty()));
        Ok(receipts)
    }

    /// Return verified local break-glass receipts still pending delayed reconciliation to
    /// `molten/observe/1`.
    ///
    /// # Errors
    /// Returns a diagnostic if audit chain verification fails.
    pub fn pending_observe_reconciliation_receipts(
        &self,
    ) -> Result<Vec<molten_vault_core::BreakGlassLocalAuditReceipt>, String> {
        let receipts = self.load_and_verify_audit_log()?;
        Ok(receipts.into_iter().filter(|receipt| receipt.pending_observe_reconciliation).collect())
    }

    fn ensure_machine(&mut self) -> Result<&mut molten_vault_core::BreakGlassLocalRecoveryMachine, String> {
        if self.active_machine.is_none() {
            let anchor = self.load_anchor()?;
            let machine = molten_vault_core::BreakGlassLocalRecoveryMachine::new(anchor)
                .map_err(|err| format!("failed to initialize local recovery machine: {err}"))?;
            self.active_machine = Some(machine);
        }
        self.active_machine.as_mut().ok_or_else(|| String::from("local recovery machine unavailable"))
    }

    fn last_verified_audit_digest_ref(&self) -> Result<Option<String>, String> {
        let existing = self.load_and_verify_audit_log()?;
        Ok(existing.last().map(|receipt| format!("blake3:{}", receipt.receipt_digest_blake3)))
    }

    fn append_audit_receipt(&self, receipt: &molten_vault_core::BreakGlassLocalAuditReceipt) -> Result<(), String> {
        receipt
            .verify_integrity()
            .map_err(|err| format!("refusing to persist invalid break-glass audit receipt: {err}"))?;
        let path = self.state_dir.join(BREAK_GLASS_AUDIT_LOG_FILENAME);
        crate::persist::reject_immutable_store_path(&path, "break-glass audit log")?;
        let line = serde_json::to_string(receipt)
            .map_err(|err| format!("failed to serialize break-glass audit receipt: {err}"))?;
        fsio::append_private_line(&path, &line)
    }
}
