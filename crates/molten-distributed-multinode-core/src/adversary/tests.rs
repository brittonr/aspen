//! Unit tests for [`super`] deterministic multi-node and cross-ISA chaos qualification.

use super::*;

#[test]
fn splitmix64_and_repro_token_roundtrip_are_canonical_and_deterministic() {
    let token = format_repro_token(0x0000_0000_dead_beef);
    assert_eq!(token, "aspen-chaos-v1:seed=00000000deadbeef");
    assert_eq!(parse_repro_token(&token).unwrap(), 0x0000_0000_dead_beef);
    assert!(parse_repro_token("aspen-chaos-v1:seed=00000000DEADBEEF").is_err());
    assert!(parse_repro_token("aspen-chaos-v1:seed=deadbeef").is_err());
    assert!(parse_repro_token("wrong:seed=00000000deadbeef").is_err());

    let mut a = SplitMix64::new(0);
    let mut b = SplitMix64::new(0);
    for _ in 0..32 {
        assert_eq!(a.next_u64(), b.next_u64());
    }
}

#[test]
fn qualification_campaign_128_seeds_three_node_and_five_node_pass_all_invariants() {
    let report_3 = run_qualification_campaign(ClusterSize::ThreeNode, SeedRange {
        seed_start: 0,
        seed_count: 128,
    })
    .unwrap();
    assert_eq!(report_3.seeds_executed, 128);
    assert_eq!(report_3.total_disk_loss_recoveries, 128);
    assert_eq!(report_3.total_failovers_b_c_b, 128);
    assert!(report_3.total_committed_writes >= 128 * 10);
    assert!(report_3.aggregate_trace_digest.starts_with("blake3:"));

    let report_5 = run_qualification_campaign(ClusterSize::FiveNode, SeedRange {
        seed_start: 1_000,
        seed_count: 128,
    })
    .unwrap();
    assert_eq!(report_5.seeds_executed, 128);
    assert_eq!(report_5.total_disk_loss_recoveries, 128);
    assert_eq!(report_5.total_failovers_b_c_b, 128);
    assert!(report_5.total_committed_writes >= 128 * 10);
    assert!(report_5.aggregate_trace_digest.starts_with("blake3:"));
}

#[test]
fn exact_replay_determinism_produces_identical_blake3_trace_digests() {
    for seed in [0u64, 1, 42, 1337, u64::MAX] {
        let r3 = verify_seed_determinism(ChaosRunConfig::standard(seed, ClusterSize::ThreeNode)).unwrap();
        assert!(r3.single_member_disk_loss_recovered);
        assert!(r3.b_to_c_to_b_completed);
        assert!(r3.stats.asymmetric_partitions >= 1);
        assert!(r3.stats.sigkill_crashes >= 2);
        assert!(r3.stats.stale_epoch_rejections >= 1);
        assert!(r3.stats.duplicate_commands_suppressed >= 1);

        let r5 = verify_seed_determinism(ChaosRunConfig::standard(seed, ClusterSize::FiveNode)).unwrap();
        assert!(r5.single_member_disk_loss_recovered);
        assert!(r5.b_to_c_to_b_completed);
    }
}

#[test]
fn negative_invariant_oracles_always_fire_on_injected_violations() {
    let split_brain = run_chaos_seed(ChaosRunConfig {
        seed: 7,
        cluster_size: ClusterSize::ThreeNode,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectSplitBrain,
    });
    assert!(matches!(
        split_brain,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::SplitBrain { .. })
    ));

    let lost_write = run_chaos_seed(ChaosRunConfig {
        seed: 7,
        cluster_size: ClusterSize::FiveNode,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectLostCommittedWrite,
    });
    assert!(matches!(
        lost_write,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::LinearizabilityViolation { .. })
    ));

    let bypass = run_chaos_seed(ChaosRunConfig {
        seed: 7,
        cluster_size: ClusterSize::ThreeNode,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectUnauthorizedEffectBypass,
    });
    assert!(matches!(
        bypass,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::UnauthorizedEffectBypass { .. })
    ));
}

#[test]
fn cross_isa_qualification_campaign_256_seeds_heterogeneous_fleet_passes_all_invariants() {
    let report = run_cross_isa_qualification_campaign(SeedRange {
        seed_start: 0,
        seed_count: 256,
    })
    .unwrap();
    assert_eq!(report.seeds_executed, 256);
    assert_eq!(report.total_cross_isa_migrations, 256 * 2);
    assert_eq!(report.total_disk_loss_recoveries, 256);
    assert_eq!(report.total_duplicate_commands_suppressed, 256 * 2);
    assert_eq!(report.total_stale_epoch_rejections, 256 * 2);
    assert!(report.total_committed_writes >= 256 * 10);
    assert!(report.aggregate_trace_digest.starts_with("blake3:"));
}

#[test]
fn cross_isa_replay_determinism_produces_identical_blake3_trace_digests() {
    for seed in [0u64, 7, 42, 255, u64::MAX] {
        let report = verify_cross_isa_seed_determinism(CrossIsaFleetConfig::standard(seed)).unwrap();
        assert!(report.x86_to_arm_to_x86_completed);
        assert!(report.single_member_disk_loss_recovered);
        assert_eq!(report.final_owner, "aspen2");
        assert_eq!(report.final_owner_arch, SimNodeArch::X86_64Linux);
        assert_eq!(report.final_epoch, 3);
        assert_eq!(report.migrations.len(), 2);
        assert_eq!(report.migrations[0].from_node, "aspen1");
        assert_eq!(report.migrations[0].to_node, "britton-mac-pro");
        assert_eq!(report.migrations[0].to_arch, SimNodeArch::Aarch64Linux);
        assert_eq!(report.migrations[1].from_node, "britton-mac-pro");
        assert_eq!(report.migrations[1].to_node, "aspen2");
        assert_eq!(report.migrations[1].to_arch, SimNodeArch::X86_64Linux);
        assert!(report.stats.asymmetric_partitions >= 2);
        assert!(report.stats.sigkill_crashes >= 3);
        assert_eq!(report.stats.stale_epoch_rejections, 2);
        assert_eq!(report.stats.duplicate_commands_suppressed, 2);
    }
}

#[test]
fn cross_isa_negative_oracles_catch_snapshot_corruption_double_execution_and_split_brain() {
    let corrupted = run_cross_isa_chaos_seed(CrossIsaFleetConfig {
        seed: 19,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectSnapshotCorruption,
    });
    assert!(matches!(
        corrupted,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::SnapshotCorruptionDetected { .. })
    ));

    let double_exec = run_cross_isa_chaos_seed(CrossIsaFleetConfig {
        seed: 19,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectCrossIsaDoubleExecution,
    });
    assert!(matches!(
        double_exec,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::DuplicateSideEffectDetected { .. })
    ));

    let split_brain = run_cross_isa_chaos_seed(CrossIsaFleetConfig {
        seed: 19,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectSplitBrain,
    });
    assert!(matches!(
        split_brain,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::SplitBrain { .. })
    ));

    let lost_write = run_cross_isa_chaos_seed(CrossIsaFleetConfig {
        seed: 19,
        lease_ticks: DEFAULT_SIM_LEASE_TICKS,
        probe: ChaosFaultProbe::InjectLostCommittedWrite,
    });
    assert!(matches!(
        lost_write,
        Err(ChaosHarnessError::InvariantFailed { violation, .. })
            if matches!(violation.as_ref(), InvariantViolation::LinearizabilityViolation { .. })
    ));
}
