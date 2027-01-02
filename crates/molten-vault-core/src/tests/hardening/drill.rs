//! Break-Glass Local Recovery machine and hardware-console anti-replay tests.

fn console_hw_request(
    reason: &str,
    now_ms: u64,
    challenge_nonce_hex: alloc::string::String,
    signature_bytes: alloc::vec::Vec<u8>,
) -> crate::BreakGlassRecoveryRequest {
    crate::BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from(reason),
        requested_scopes: alloc::vec![crate::BreakGlassRecoveryScope::Repair],
        requested_ttl_secs: 300,
        is_delegation_requested: false,
        prev_audit_receipt_ref: None,
        now_ms,
        proof: crate::BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: crate::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            local_console_tty: alloc::string::String::from("/dev/ttyS0"),
            challenge_nonce_hex,
            signature_bytes,
        },
    }
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_local_recovery_machine_enforces_zero_network_ttl_and_non_delegable() {
    let kek = crate::ClusterKek::from_bytes([0x7E; 32]);
    let shares = crate::split_root_kek_two_of_four(&kek, &[0x31; 32]).expect("split");
    let oracle = super::TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let mut machine =
        crate::BreakGlassLocalRecoveryMachine::new(super::sample_recovery_anchor(&kek, &oracle.public_key()))
            .expect("init");
    assert!(!machine.requires_network());
    assert!(!machine.requires_raft_quorum());

    let unwired = crate::BreakGlassRecoveryPorts::fail_closed_unwired();
    let delegable_req = crate::BreakGlassRecoveryRequest {
        actor: alloc::string::String::from("britton"),
        reason: alloc::string::String::from("attempted-delegation"),
        requested_scopes: alloc::vec![crate::BreakGlassRecoveryScope::Unseal],
        requested_ttl_secs: 300,
        is_delegation_requested: true,
        prev_audit_receipt_ref: None,
        now_ms: 1_700_000_000_000,
        proof: crate::BreakGlassRecoveryProof::OfflineTwoOfFourShares {
            shares: alloc::vec![shares[1].clone(), shares[3].clone()],
        },
    };
    let err = machine.execute(&delegable_req, &unwired).expect_err("delegation must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("non-delegable")));
    assert_eq!(machine.phase(), crate::BreakGlassRecoveryPhase::Denied);

    let mut valid_req = delegable_req;
    valid_req.is_delegation_requested = false;
    let out = machine.execute(&valid_req, &unwired).expect("offline 2-of-4 succeeds without hardware ports");
    assert_eq!(machine.phase(), crate::BreakGlassRecoveryPhase::CapabilityMinted);
    assert!(!out.capability.is_delegable);
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_hardware_console_enforces_single_use_challenge_anti_replay_and_asymmetric_ports() {
    let kek = crate::ClusterKek::from_bytes([0x7E; 32]);
    let oracle = super::TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let tpm_key_port = super::TestTpmSealedKeyPort([0x88; 32]);
    let ports = crate::BreakGlassRecoveryPorts {
        hardware_assertion_verifier: &oracle,
        recovery_signing_key_port: &tpm_key_port,
    };
    let mut machine =
        crate::BreakGlassLocalRecoveryMachine::new(super::sample_recovery_anchor(&kek, &oracle.public_key()))
            .expect("init");

    let caller_nonce = [0xEE; 32];
    let caller_sig = oracle.sign_challenge(super::ConsoleChallengeSpec {
        node_id: "node-01",
        generation: 5,
        key_id: "yubikey-console",
        tty: "/dev/ttyS0",
        nonce: &caller_nonce,
    });
    let caller_req = console_hw_request(
        "caller-chosen-nonce",
        1_700_000_010_000,
        crate::identity::encoding::encode_lower_hex(&caller_nonce),
        caller_sig,
    );
    let err = machine.execute(&caller_req, &ports).expect_err("caller-chosen nonce must deny");
    assert!(matches!(err, crate::SecretError::Unauthorized(ref m) if m.contains("not issued")));

    let issued_nonce = [0xC1; 32];
    let challenge = machine
        .issue_console_challenge(&crate::IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: issued_nonce,
            now_ms: 1_700_000_010_000,
            ttl_ms: 60_000,
        })
        .expect("challenge issues");
    let valid_sig = oracle.sign_challenge(super::ConsoleChallengeSpec {
        node_id: "node-01",
        generation: 5,
        key_id: "yubikey-console",
        tty: "/dev/ttyS0",
        nonce: &issued_nonce,
    });
    let valid_hw_req = console_hw_request("caller-chosen-nonce", 1_700_000_010_000, challenge.nonce_hex, valid_sig);
    let unwired_err = machine
        .execute(&valid_hw_req, &crate::BreakGlassRecoveryPorts::fail_closed_unwired())
        .expect_err("unwired verifier must fail closed");
    assert!(matches!(unwired_err, crate::SecretError::Unauthorized(ref m) if m.contains("asymmetric")));

    let out = machine.execute(&valid_hw_req, &ports).expect("valid hardware assertion succeeds");
    crate::verify_break_glass_audit_chain(&[out.audit_receipt]).expect("single receipt verifies");

    let replay_err = machine.execute(&valid_hw_req, &ports).expect_err("replayed assertion must deny");
    assert!(matches!(replay_err, crate::SecretError::Unauthorized(ref m) if m.contains("replay denied")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_hardware_console_rejects_expired_challenge() {
    let kek = crate::ClusterKek::from_bytes([0x7E; 32]);
    let oracle = super::TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let tpm_key_port = super::TestTpmSealedKeyPort([0x88; 32]);
    let ports = crate::BreakGlassRecoveryPorts {
        hardware_assertion_verifier: &oracle,
        recovery_signing_key_port: &tpm_key_port,
    };
    let mut machine =
        crate::BreakGlassLocalRecoveryMachine::new(super::sample_recovery_anchor(&kek, &oracle.public_key()))
            .expect("init");

    let exp_nonce = [0xC2; 32];
    let exp_challenge = machine
        .issue_console_challenge(&crate::IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: exp_nonce,
            now_ms: 1_700_000_010_000,
            ttl_ms: 5_000,
        })
        .expect("exp challenge issues");
    let exp_sig = oracle.sign_challenge(super::ConsoleChallengeSpec {
        node_id: "node-01",
        generation: 5,
        key_id: "yubikey-console",
        tty: "/dev/ttyS0",
        nonce: &exp_nonce,
    });
    let exp_req = console_hw_request("expired-console-challenge", 1_700_000_020_000, exp_challenge.nonce_hex, exp_sig);
    let exp_err = machine.execute(&exp_req, &ports).expect_err("expired challenge must deny");
    assert!(matches!(exp_err, crate::SecretError::Unauthorized(ref m) if m.contains("expired")));
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_pending_challenge_spam_evicts_expired_entries_without_lockout() {
    let kek = crate::ClusterKek::from_bytes([0x7E; 32]);
    let oracle = super::TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let mut machine =
        crate::BreakGlassLocalRecoveryMachine::new(super::sample_recovery_anchor(&kek, &oracle.public_key()))
            .expect("init");
    let t0 = 1_700_000_000_000;
    let ttl_ms = 5_000;

    for i in 1..=crate::MAX_PENDING_CONSOLE_CHALLENGES {
        let _ = machine
            .issue_console_challenge(&crate::IssueConsoleChallengeInput {
                key_id: "yubikey-console",
                local_console_tty: "/dev/ttyS0",
                entropy: super::nonce_for_index(i),
                now_ms: t0,
                ttl_ms,
            })
            .expect("slot within 64 pending cap succeeds");
    }
    assert_eq!(machine.pending_challenge_count(), 64);

    let overflow_err = machine
        .issue_console_challenge(&crate::IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: super::nonce_for_index(999),
            now_ms: t0 + 1_000,
            ttl_ms,
        })
        .expect_err("exceeding 64 active pending challenges must deny");
    assert!(matches!(overflow_err, crate::SecretError::Unauthorized(ref m) if m.contains("limit exceeded")));

    let fresh = machine
        .issue_console_challenge(&crate::IssueConsoleChallengeInput {
            key_id: "yubikey-console",
            local_console_tty: "/dev/ttyS0",
            entropy: super::nonce_for_index(1_000),
            now_ms: t0 + ttl_ms,
            ttl_ms,
        })
        .expect("expired pending challenges must be evicted on issue");
    assert_eq!(machine.pending_challenge_count(), 1);
    assert_eq!(fresh.issued_at_ms, t0 + ttl_ms);
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn break_glass_used_nonce_ledger_prunes_expired_entries_while_denying_unexpired_replay() {
    let kek = crate::ClusterKek::from_bytes([0x7E; 32]);
    let oracle = super::TestHardwareConsoleOracle {
        is_asymmetric: true,
        device_private_key: [0xAB; 32],
    };
    let tpm_key_port = super::TestTpmSealedKeyPort([0x88; 32]);
    let ports = crate::BreakGlassRecoveryPorts {
        hardware_assertion_verifier: &oracle,
        recovery_signing_key_port: &tpm_key_port,
    };
    let mut machine =
        crate::BreakGlassLocalRecoveryMachine::new(super::sample_recovery_anchor(&kek, &oracle.public_key()))
            .expect("init");

    let base_ms = 1_700_000_000_000;
    let ttl_ms = 5_000;
    let mut last_nonce = [0u8; 32];
    let mut last_hex = alloc::string::String::new();
    let mut last_now_ms = base_ms;
    for i in 1..=(crate::MAX_USED_CONSOLE_NONCES + 5) {
        let now_ms = base_ms + (i * 10_000);
        let nonce = super::nonce_for_index(i);
        let challenge = machine
            .issue_console_challenge(&crate::IssueConsoleChallengeInput {
                key_id: "yubikey-console",
                local_console_tty: "/dev/ttyS0",
                entropy: nonce,
                now_ms,
                ttl_ms,
            })
            .expect("long-lived node challenge must never lock out");
        let sig = oracle.sign_challenge(super::ConsoleChallengeSpec {
            node_id: "node-01",
            generation: 5,
            key_id: "yubikey-console",
            tty: "/dev/ttyS0",
            nonce: &nonce,
        });
        let req = console_hw_request("long-lived-drill", now_ms + 1_000, challenge.nonce_hex.clone(), sig);
        let _ = machine.execute(&req, &ports).expect("recovery beyond 1024 lifetime drills succeeds");
        assert_eq!(machine.active_used_nonce_count(), 1);
        last_nonce = nonce;
        last_hex = challenge.nonce_hex;
        last_now_ms = now_ms + 1_000;
    }

    let replay_sig = oracle.sign_challenge(super::ConsoleChallengeSpec {
        node_id: "node-01",
        generation: 5,
        key_id: "yubikey-console",
        tty: "/dev/ttyS0",
        nonce: &last_nonce,
    });
    let replay_req =
        console_hw_request("unexpired-replay-attempt", last_now_ms + 500, last_hex.clone(), replay_sig.clone());
    let replay_err = machine.execute(&replay_req, &ports).expect_err("unexpired replay must deny");
    assert!(matches!(replay_err, crate::SecretError::Unauthorized(ref m) if m.contains("replay denied")));

    let expired_req =
        console_hw_request("unexpired-replay-attempt", last_now_ms + ttl_ms + 1_000, last_hex, replay_sig);
    let post_exp_err = machine.execute(&expired_req, &ports).expect_err("expired replay must deny");
    assert!(matches!(post_exp_err, crate::SecretError::Unauthorized(ref m) if m.contains("not issued")));
}
