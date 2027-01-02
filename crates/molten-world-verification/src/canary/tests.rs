use super::*;

fn hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

struct StubExtent {
    admit: bool,
}
impl ExtentAdmissionPort for StubExtent {
    fn admit_extent(&mut self, _candidate: &ShadowUpgradeCandidate) -> Result<String, ShadowUpgradeGateError> {
        if self.admit {
            Ok(hex("extent-receipt-v2"))
        } else {
            Err(ShadowUpgradeGateError::ExtentAdmissionDenied {
                reason: "W^X remeasurement failed".into(),
            })
        }
    }
}

struct StubWasmPolicy {
    admit: bool,
}
impl WasmPolicyPort for StubWasmPolicy {
    fn admit_wasm_policy(&mut self, _candidate: &ShadowUpgradeCandidate) -> Result<String, ShadowUpgradeGateError> {
        if self.admit {
            Ok(hex("wasm-policy-receipt-v2"))
        } else {
            Err(ShadowUpgradeGateError::WasmPolicyDenied {
                reason: "capability blob:put not granted".into(),
            })
        }
    }
}

struct StubSpaceWasm {
    succeed: bool,
}
impl SpaceWasmShadowPort for StubSpaceWasm {
    fn rebase_in_shadow(
        &mut self,
        _active: &ActiveStateSnapshot,
        _candidate: &ShadowUpgradeCandidate,
    ) -> Result<ShadowRebaseOutcome, ShadowUpgradeGateError> {
        if self.succeed {
            Ok(ShadowRebaseOutcome {
                rebased_prolly_root_digest: hex("prolly-root-v2"),
                shadow_receipt_digest: hex("shadow-rebase-v2"),
            })
        } else {
            Err(ShadowUpgradeGateError::ShadowRebaseFailed {
                reason: "probe parity mismatch".into(),
            })
        }
    }
}

struct StubChecker {
    pass: bool,
}
impl WorldParityVerificationPort for StubChecker {
    fn verify_shadow_world(
        &mut self,
        _active: &ActiveStateSnapshot,
        _candidate: &ShadowUpgradeCandidate,
        _rebased: &ShadowRebaseOutcome,
    ) -> Result<String, ShadowUpgradeGateError> {
        if self.pass {
            Ok(hex("world-verification-v2"))
        } else {
            Err(ShadowUpgradeGateError::WorldVerificationDenied {
                reason: "crash-restart parity diverged".into(),
            })
        }
    }
}

struct StubReliability {
    healthy: bool,
}
impl ReliabilitySloPort for StubReliability {
    fn evaluate_slo(
        &mut self,
        _candidate: &ShadowUpgradeCandidate,
        _rebased: &ShadowRebaseOutcome,
    ) -> Result<String, ShadowUpgradeGateError> {
        if self.healthy {
            Ok(hex("reliability-slo-v2"))
        } else {
            Err(ShadowUpgradeGateError::ReliabilitySloDenied {
                reason: "p99 latency regression exceeded threshold".into(),
            })
        }
    }
}

fn base_snapshot() -> ActiveStateSnapshot {
    ActiveStateSnapshot {
        world_id: "world-prod-1".into(),
        generation: 5,
        prolly_root_digest: hex("prolly-root-v1"),
        executable_extent_digest: hex("extent-v1"),
        spacewasm_module_digest: hex("wasm-v1"),
        catalog_ref: "catalog/svc:v1".into(),
    }
}

fn valid_candidate() -> ShadowUpgradeCandidate {
    ShadowUpgradeCandidate {
        service_id: "svc-ledger".into(),
        base_world_generation: 5,
        base_prolly_root_digest: hex("prolly-root-v1"),
        candidate_extent_digest: hex("extent-v2"),
        candidate_wasm_module_digest: hex("wasm-v2"),
        candidate_catalog_ref: "catalog/svc:v2".into(),
        migration_recipe_ref: "storage-migration-recipe-v1:5-to-6".into(),
        rollback_recipe_ref: "storage-migration-rollback-v1:6-to-5".into(),
        test_evidence_ref: "shadow-replay-evidence:6".into(),
    }
}

struct GateFlags {
    extent: bool,
    wasm_policy: bool,
    spacewasm: bool,
    verification: bool,
    reliability: bool,
}

impl GateFlags {
    const fn all() -> Self {
        Self {
            extent: true,
            wasm_policy: true,
            spacewasm: true,
            verification: true,
            reliability: true,
        }
    }
}

fn run_gates(
    coordinator: &mut ShadowUpgradeCoordinator,
    candidate: &ShadowUpgradeCandidate,
    flags: GateFlags,
) -> Result<ShadowUpgradeGateReceipt, ShadowUpgradeGateError> {
    debug_assert!(!candidate.service_id.is_empty());
    debug_assert!(!coordinator.active_world().world_id.is_empty());
    let mut extent = StubExtent { admit: flags.extent };
    let mut wasm_policy = StubWasmPolicy {
        admit: flags.wasm_policy,
    };
    let mut spacewasm = StubSpaceWasm {
        succeed: flags.spacewasm,
    };
    let mut verification = StubChecker {
        pass: flags.verification,
    };
    let mut reliability = StubReliability {
        healthy: flags.reliability,
    };
    coordinator.execute_shadow_upgrade(candidate, super::ShadowUpgradePorts {
        extent: &mut extent,
        wasm_policy: &mut wasm_policy,
        spacewasm: &mut spacewasm,
        verification: &mut verification,
        reliability: &mut reliability,
    })
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn every_gate_denial_aborts_promotion_with_zero_active_state_mutation() -> Result<(), ShadowUpgradeGateError> {
    let mut coordinator = ShadowUpgradeCoordinator::new(base_snapshot())?;
    let snapshot_before = coordinator.active_world().clone();
    let candidate = valid_candidate();

    let cases = [
        (
            GateFlags {
                extent: false,
                ..GateFlags::all()
            },
            ShadowUpgradeGateError::ExtentAdmissionDenied {
                reason: "W^X remeasurement failed".into(),
            },
        ),
        (
            GateFlags {
                wasm_policy: false,
                ..GateFlags::all()
            },
            ShadowUpgradeGateError::WasmPolicyDenied {
                reason: "capability blob:put not granted".into(),
            },
        ),
        (
            GateFlags {
                spacewasm: false,
                ..GateFlags::all()
            },
            ShadowUpgradeGateError::ShadowRebaseFailed {
                reason: "probe parity mismatch".into(),
            },
        ),
        (
            GateFlags {
                verification: false,
                ..GateFlags::all()
            },
            ShadowUpgradeGateError::WorldVerificationDenied {
                reason: "crash-restart parity diverged".into(),
            },
        ),
        (
            GateFlags {
                reliability: false,
                ..GateFlags::all()
            },
            ShadowUpgradeGateError::ReliabilitySloDenied {
                reason: "p99 latency regression exceeded threshold".into(),
            },
        ),
    ];

    for (flags, expected_err) in cases {
        let err = run_gates(&mut coordinator, &candidate, flags);
        assert_eq!(err, Err(expected_err));
        assert_eq!(coordinator.active_world(), &snapshot_before);
        assert!(coordinator.receipts().is_empty());
    }
    Ok(())
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn unanimous_gate_admission_promotes_atomically_and_auto_rolls_back_on_slo_regression()
-> Result<(), ShadowUpgradeGateError> {
    let mut coordinator = ShadowUpgradeCoordinator::new(base_snapshot())?;
    let candidate = valid_candidate();

    let receipt = run_gates(&mut coordinator, &candidate, GateFlags {
        extent: true,
        wasm_policy: true,
        spacewasm: true,
        verification: true,
        reliability: true,
    })?;
    assert_eq!(receipt.action, "promote");
    assert_eq!(receipt.from_generation, 5);
    assert_eq!(receipt.to_generation, 6);
    assert_eq!(verify_shadow_upgrade_gate_receipt(&receipt), Ok(()));
    assert_eq!(coordinator.active_world().generation, 6);
    assert_eq!(coordinator.active_world().prolly_root_digest, hex("prolly-root-v2"));
    assert_eq!(coordinator.rollback_snapshot(), Some(&base_snapshot()));

    let rebased = ShadowRebaseOutcome {
        rebased_prolly_root_digest: hex("prolly-root-v2"),
        shadow_receipt_digest: hex("shadow-rebase-v2"),
    };

    let healthy_check =
        coordinator
            .evaluate_post_promotion_slo_or_rollback(&candidate, &rebased, &mut StubReliability { healthy: true })?;
    assert!(healthy_check.is_none());
    assert_eq!(coordinator.active_world().generation, 6);

    let rollback = coordinator
        .evaluate_post_promotion_slo_or_rollback(&candidate, &rebased, &mut StubReliability { healthy: false })?;
    let Some(rollback_receipt) = rollback else {
        return Err(ShadowUpgradeGateError::NoRollbackSnapshotAvailable);
    };
    assert_eq!(rollback_receipt.action, "auto-rollback");
    assert_eq!(rollback_receipt.from_generation, 6);
    assert_eq!(rollback_receipt.to_generation, 5);
    assert_eq!(verify_shadow_upgrade_gate_receipt(&rollback_receipt), Ok(()));
    assert_eq!(coordinator.active_world(), &base_snapshot());
    assert!(coordinator.rollback_snapshot().is_none());
    assert_eq!(coordinator.receipts().len(), 2);

    let mut tampered = receipt;
    tampered.to_generation = 99;
    assert!(matches!(
        verify_shadow_upgrade_gate_receipt(&tampered),
        Err(ShadowUpgradeGateError::ReceiptDigestMismatch { .. })
    ));
    Ok(())
}
