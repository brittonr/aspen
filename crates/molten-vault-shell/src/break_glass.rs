//! Zero-network, zero-Raft local console Break-Glass Recovery runner for `aspen-vault`.
//!
//! Structural isolation invariant: this module imports ZERO networking (`iroh`, `hyper`,
//! `tokio::net`) and ZERO Raft consensus crates. It reads only locally sealed public-key-only
//! anchor & Shamir share files (rejecting symlinks and immutable store paths) and appends
//! hash-chained [`molten_vault_core::BreakGlassLocalAuditReceipt`] entries atomically to
//! `<state_dir>/break-glass-audit.jsonl` for delayed reconciliation onto `molten/observe/1`.

use std::io::Write;

/// Filename of the locally sealed public-key-only recovery anchor inside a vault state directory.
pub const LOCAL_RECOVERY_ANCHOR_FILENAME: &str = "break-glass-anchor.json";
/// Filename of the tamper-evident hash-chained local break-glass audit log.
pub const BREAK_GLASS_AUDIT_LOG_FILENAME: &str = "break-glass-audit.jsonl";

const MAX_LOCAL_ANCHOR_BYTES: u64 = 65_536;
const MAX_BREAK_GLASS_AUDIT_LOG_BYTES: u64 = 1_048_576;
const MAX_BREAK_GLASS_AUDIT_RECEIPTS: usize = 4_096;

/// Request to execute offline `2-of-4` share recovery from local share files.
#[derive(Clone, Debug)]
pub struct LocalOfflineShareRecoveryInput {
    pub share_files: Vec<(molten_vault_core::CustodyDomainSlot, std::path::PathBuf)>,
    pub actor: String,
    pub reason: String,
    pub scopes: Vec<molten_vault_core::BreakGlassRecoveryScope>,
    pub ttl_secs: u64,
    pub now_ms: u64,
}

/// Request to execute asymmetric physical hardware-key console recovery at a local TTY/serial
/// device using a challenge previously issued by
/// [`LocalBreakGlassRunner::issue_console_challenge`].
#[derive(Clone, Debug)]
pub struct LocalHardwareKeyRecoveryInput {
    pub key_id: String,
    pub root_kind: molten_vault_core::HardwareAttestationRootKind,
    pub local_console_tty: String,
    pub challenge_nonce_hex: String,
    pub signature_bytes: Vec<u8>,
    pub actor: String,
    pub reason: String,
    pub scopes: Vec<molten_vault_core::BreakGlassRecoveryScope>,
    pub ttl_secs: u64,
    pub now_ms: u64,
}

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
        write_private_file(&path, &payload)?;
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
    /// ([`crate::OsVaultRng`]).
    ///
    /// # Errors
    /// Returns a diagnostic if anchor loading, OS randomness, or challenge validation fails.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn issue_console_challenge(
        &mut self,
        key_id: &str,
        local_console_tty: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> Result<molten_vault_core::ConsoleRecoveryChallenge, String> {
        self.issue_console_challenge_with(key_id, local_console_tty, now_ms, ttl_ms, &crate::OsVaultRng)
    }

    /// Issue a single-use, expiring console challenge using an injected [`crate::VaultRng`] port.
    ///
    /// # Errors
    /// Returns a diagnostic if anchor loading, randomness, or challenge validation fails.
    pub fn issue_console_challenge_with(
        &mut self,
        key_id: &str,
        local_console_tty: &str,
        now_ms: u64,
        ttl_ms: u64,
        rng: &dyn crate::VaultRng,
    ) -> Result<molten_vault_core::ConsoleRecoveryChallenge, String> {
        let mut entropy = [0_u8; 32];
        rng.fill_bytes(&mut entropy)
            .map_err(|_| String::from("failed to generate console challenge entropy"))?;
        let machine = self.ensure_machine()?;
        machine
            .issue_console_challenge(&molten_vault_core::IssueConsoleChallengeInput {
                key_id,
                local_console_tty,
                entropy,
                now_ms,
                ttl_ms,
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
        append_private_line(&path, &line)
    }
}

fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|err| format!("cannot open {} for writing: {err}", path.display()))?;
    file.write_all(bytes).map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    file.sync_all().map_err(|err| format!("cannot fsync {}: {err}", path.display()))?;
    Ok(())
}

fn append_private_line(path: &std::path::Path, line: &str) -> Result<(), String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|err| format!("cannot open {} for append: {err}", path.display()))?;
    writeln!(file, "{line}").map_err(|err| format!("cannot append to {}: {err}", path.display()))?;
    file.sync_all().map_err(|err| format!("cannot fsync {}: {err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use molten_vault_core::HardwareAssertionVerifierPort;
    use molten_vault_core::RecoveryCapabilityKeyPort;

    use super::*;

    struct TestShellHardwareOracle {
        public_key: [u8; 32],
        expected_sig: Vec<u8>,
    }

    impl HardwareAssertionVerifierPort for TestShellHardwareOracle {
        fn is_asymmetric_hardware_verifier(&self) -> bool {
            true
        }

        fn verify_hardware_assertion(
            &self,
            input: &molten_vault_core::HardwareConsoleAssertionInput<'_>,
        ) -> Result<(), molten_vault_core::SecretError> {
            if input.public_key_bytes == &self.public_key && input.signature_bytes == self.expected_sig.as_slice() {
                Ok(())
            } else {
                Err(molten_vault_core::SecretError::Unauthorized(String::from("bad hardware signature")))
            }
        }
    }

    struct TestShellTpmKeyPort([u8; 32]);

    impl RecoveryCapabilityKeyPort for TestShellTpmKeyPort {
        fn unseal_local_recovery_signing_key(
            &self,
            _node_id: &str,
            _generation: u64,
        ) -> Result<molten_vault_core::CapabilityAuthorityKey, molten_vault_core::SecretError> {
            Ok(molten_vault_core::CapabilityAuthorityKey::from_bytes(self.0))
        }
    }

    fn hex_32(bytes: &[u8; 32]) -> String {
        hex::encode(bytes)
    }

    fn setup_recovery_workspace(
        kek: &molten_vault_core::ClusterKek,
        hw_public_key: &[u8; 32],
    ) -> (tempfile::TempDir, std::path::PathBuf, LocalBreakGlassRunner) {
        let dir = tempfile::tempdir().expect("tempdir");
        let shares_dir = dir.path().join("shares");
        std::fs::create_dir_all(&shares_dir).expect("create shares dir");
        let split_summary =
            crate::persist::write_kek_shares_dir(kek, 2, 4, &shares_dir).expect("split 2-of-4 KEK shares");
        assert_eq!(split_summary.share_files.len(), 4);

        let anchor = molten_vault_core::SealedLocalRecoveryAnchor {
            schema: molten_vault_core::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA.to_owned(),
            node_id: "britton-desktop".to_owned(),
            generation: 42,
            kek_commitment_blake3: hex_32(&molten_vault_core::compute_kek_commitment(kek.as_bytes())),
            admitted_hardware_keys: vec![molten_vault_core::AdmittedHardwareRecoveryKey {
                key_id: "yubikey-5c-primary".to_owned(),
                root_kind: molten_vault_core::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
                public_key_hex: hex_32(hw_public_key),
            }],
        };
        let mut runner = LocalBreakGlassRunner::new(dir.path().to_path_buf()).expect("runner binds local dir");
        assert!(!runner.requires_network());
        assert!(!runner.requires_raft_quorum());
        runner.write_anchor(&anchor).expect("write anchor");
        (dir, shares_dir, runner)
    }

    // r[verify molten.authority.threshold_root_and_break_glass_recovery]
    #[test]
    fn local_break_glass_runner_succeeds_offline_with_two_of_four_shares_and_denies_invalid() {
        let kek = molten_vault_core::ClusterKek::from_bytes([0x5A; 32]);
        let (_dir, shares_dir, mut runner) = setup_recovery_workspace(&kek, &[0x91; 32]);

        let outcome = runner
            .execute_offline_share_recovery(&LocalOfflineShareRecoveryInput {
                share_files: vec![
                    (molten_vault_core::CustodyDomainSlot::PhysicalFido2YubiKey, shares_dir.join("share-3.json")),
                    (
                        molten_vault_core::CustodyDomainSlot::OfflineMetalPaperRecoveryShard,
                        shares_dir.join("share-4.json"),
                    ),
                ],
                actor: "britton".to_owned(),
                reason: "raft-quorum-lost-offline-console-recovery".to_owned(),
                scopes: vec![
                    molten_vault_core::BreakGlassRecoveryScope::Unseal,
                    molten_vault_core::BreakGlassRecoveryScope::Repair,
                ],
                ttl_secs: 600,
                now_ms: 1_700_000_000_000,
            })
            .expect("2-of-4 offline share recovery should succeed");
        assert_eq!(outcome.recovered_kek.as_ref().map(molten_vault_core::ClusterKek::as_bytes), Some(kek.as_bytes()));
        assert!(!outcome.capability.is_delegable);
        assert_eq!(outcome.capability.expires_at_ms - outcome.capability.issued_at_ms, 600_000);
        assert!(!outcome.audit_receipt.requires_network);
        assert!(!outcome.audit_receipt.requires_raft_quorum);
        assert!(outcome.audit_receipt.pending_observe_reconciliation);

        let over_ttl_err = runner
            .execute_offline_share_recovery(&LocalOfflineShareRecoveryInput {
                share_files: vec![
                    (molten_vault_core::CustodyDomainSlot::IphoneSecureEnclaveFaceId, shares_dir.join("share-1.json")),
                    (
                        molten_vault_core::CustodyDomainSlot::MacProAppleSiliconSecureEnclave,
                        shares_dir.join("share-2.json"),
                    ),
                ],
                actor: "britton".to_owned(),
                reason: "excessive-ttl".to_owned(),
                scopes: vec![molten_vault_core::BreakGlassRecoveryScope::Unseal],
                ttl_secs: 901,
                now_ms: 1_700_000_200_000,
            })
            .expect_err("over-15m TTL must deny");
        assert!(over_ttl_err.contains("900s"), "unexpected error: {over_ttl_err}");

        let single_share_err = runner
            .execute_offline_share_recovery(&LocalOfflineShareRecoveryInput {
                share_files: vec![(
                    molten_vault_core::CustodyDomainSlot::IphoneSecureEnclaveFaceId,
                    shares_dir.join("share-1.json"),
                )],
                actor: "britton".to_owned(),
                reason: "insufficient-shares".to_owned(),
                scopes: vec![molten_vault_core::BreakGlassRecoveryScope::Unseal],
                ttl_secs: 300,
                now_ms: 1_700_000_200_000,
            })
            .expect_err("single share must deny");
        assert!(single_share_err.contains("at least 2"), "unexpected error: {single_share_err}");
    }

    // r[verify molten.authority.threshold_root_and_break_glass_recovery]
    #[test]
    fn local_break_glass_runner_hardware_console_enforces_single_use_challenge_and_detects_tamper() {
        let kek = molten_vault_core::ClusterKek::from_bytes([0x5A; 32]);
        let hw_public_key = [0x91; 32];
        let (dir, shares_dir, mut runner) = setup_recovery_workspace(&kek, &hw_public_key);

        let out1 = runner
            .execute_offline_share_recovery(&LocalOfflineShareRecoveryInput {
                share_files: vec![
                    (molten_vault_core::CustodyDomainSlot::PhysicalFido2YubiKey, shares_dir.join("share-3.json")),
                    (
                        molten_vault_core::CustodyDomainSlot::OfflineMetalPaperRecoveryShard,
                        shares_dir.join("share-4.json"),
                    ),
                ],
                actor: "britton".to_owned(),
                reason: "first-offline-recovery".to_owned(),
                scopes: vec![molten_vault_core::BreakGlassRecoveryScope::Unseal],
                ttl_secs: 300,
                now_ms: 1_700_000_000_000,
            })
            .expect("first recovery succeeds");

        let challenge = runner
            .issue_console_challenge("yubikey-5c-primary", "/dev/ttyS0", 1_700_000_090_000, 60_000)
            .expect("challenge issues");
        let sig = vec![0x77; 64];
        let oracle = TestShellHardwareOracle {
            public_key: hw_public_key,
            expected_sig: sig.clone(),
        };
        let tpm_port = TestShellTpmKeyPort([0x44; 32]);
        let ports = molten_vault_core::BreakGlassRecoveryPorts {
            hardware_assertion_verifier: &oracle,
            recovery_signing_key_port: &tpm_port,
        };

        let hw_input = LocalHardwareKeyRecoveryInput {
            key_id: "yubikey-5c-primary".to_owned(),
            root_kind: molten_vault_core::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: "/dev/ttyS0".to_owned(),
            challenge_nonce_hex: challenge.nonce_hex,
            signature_bytes: sig,
            actor: "britton".to_owned(),
            reason: "serial-console-hardware-key-recovery".to_owned(),
            scopes: vec![molten_vault_core::BreakGlassRecoveryScope::ReEnroll],
            ttl_secs: 900,
            now_ms: 1_700_000_100_000,
        };
        let out2 = runner
            .execute_hardware_key_console_recovery(&hw_input, &ports)
            .expect("hardware-key console recovery succeeds");
        assert_eq!(
            out2.audit_receipt.prev_receipt_ref.as_deref(),
            Some(format!("blake3:{}", out1.audit_receipt.receipt_digest_blake3).as_str())
        );

        // Replaying the same challenge MUST deny fail-closed!
        let replay_err = runner
            .execute_hardware_key_console_recovery(&hw_input, &ports)
            .expect_err("replayed hardware challenge must deny");
        assert!(replay_err.contains("replay denied"), "unexpected error: {replay_err}");

        let chain = runner.pending_observe_reconciliation_receipts().expect("audit chain verifies");
        assert_eq!(chain.len(), 2);

        let log_path = dir.path().join(BREAK_GLASS_AUDIT_LOG_FILENAME);
        let original = std::fs::read_to_string(&log_path).expect("read audit log");
        let tampered = original.replace("serial-console-hardware-key-recovery", "tampered-reason");
        std::fs::write(&log_path, tampered).expect("write tampered log");
        let tamper_err = runner.load_and_verify_audit_log().expect_err("tampered audit log must deny");
        assert!(tamper_err.contains("digest verification failed"), "unexpected error: {tamper_err}");
    }
}
