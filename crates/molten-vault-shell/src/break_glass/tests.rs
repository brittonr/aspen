//! Unit tests for the local zero-network, zero-Raft break-glass runner.

use molten_vault_core::HardwareAssertionVerifierPort;
use molten_vault_core::RecoveryCapabilityKeyPort;

use super::*;

struct TestHardwareOracle {
    public_key: [u8; 32],
    expected_sig: Vec<u8>,
}

impl HardwareAssertionVerifierPort for TestHardwareOracle {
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

struct TestTpmKeyPort([u8; 32]);

impl RecoveryCapabilityKeyPort for TestTpmKeyPort {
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
    let split_summary = crate::persist::write_kek_shares_dir(
        kek,
        molten_vault_core::SplitScheme {
            threshold_k: 2,
            total_n: 4,
        },
        &shares_dir,
    )
    .expect("split 2-of-4 KEK shares");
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
        .issue_console_challenge(ConsoleChallengeRequest {
            key_id: "yubikey-5c-primary",
            local_console_tty: "/dev/ttyS0",
            now_ms: 1_700_000_090_000,
            ttl_ms: 60_000,
        })
        .expect("challenge issues");
    let sig = vec![0x77; 64];
    let oracle = TestHardwareOracle {
        public_key: hw_public_key,
        expected_sig: sig.clone(),
    };
    let tpm_port = TestTpmKeyPort([0x44; 32]);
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
