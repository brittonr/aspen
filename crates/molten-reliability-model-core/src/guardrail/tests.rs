use super::*;

fn healthy_observation() -> ShadowUpgradeSloObservation {
    ShadowUpgradeSloObservation {
        baseline_p99_latency_us: 10_000,
        shadow_p99_latency_us: 12_500,
        shadow_error_rate_ppm: 200,
        shadow_availability_ppm: 999_800,
        linearizability_violations: 0,
        shadow_sample_count: 500,
        rollback_drill: RollbackDrillOutcome::Passed { latency_ms: 120 },
    }
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn admits_healthy_shadow_slo_and_triggers_auto_rollback_on_every_regression() -> Result<(), ShadowSloError> {
    let policy = ShadowUpgradeSloPolicy::default();
    let healthy = healthy_observation();

    let verdict = evaluate_shadow_upgrade_slo(&policy, &healthy)?;
    assert_eq!(verdict, ShadowSloDecision::AdmitPromotion {
        latency_delta_us: 2_500,
        headroom_error_ppm: 800,
        headroom_availability_ppm: 800,
    });
    assert!(verdict.is_admitted());

    // Latency regression triggers rollback.
    let mut slow_delta = healthy;
    slow_delta.shadow_p99_latency_us = 16_000;
    assert_eq!(
        decide_promotion_or_rollback(&policy, &slow_delta),
        ShadowSloDecision::AutoRollback(ShadowSloError::LatencyRegressed {
            baseline_us: 10_000,
            observed_us: 16_000,
            max_delta_us: 5_000,
        })
    );

    // Linearizability violation triggers rollback.
    let mut lin_bad = healthy;
    lin_bad.linearizability_violations = 1;
    assert_eq!(
        evaluate_shadow_upgrade_slo(&policy, &lin_bad),
        Err(ShadowSloError::LinearizabilityViolation {
            observed: 1,
            max_allowed: 0,
        })
    );

    // Failed rollback drill triggers rollback/denial.
    let mut no_rollback = healthy;
    no_rollback.rollback_drill = RollbackDrillOutcome::Failed;
    assert_eq!(evaluate_shadow_upgrade_slo(&policy, &no_rollback), Err(ShadowSloError::RollbackDrillFailed));

    // Availability drop triggers rollback.
    let mut avail_drop = healthy;
    avail_drop.shadow_availability_ppm = 990_000;
    assert_eq!(
        evaluate_shadow_upgrade_slo(&policy, &avail_drop),
        Err(ShadowSloError::AvailabilityBelowFloor {
            observed_ppm: 990_000,
            min_ppm: 999_000,
        })
    );

    // Insufficient samples fails closed.
    let mut few_samples = healthy;
    few_samples.shadow_sample_count = 10;
    assert_eq!(
        evaluate_shadow_upgrade_slo(&policy, &few_samples),
        Err(ShadowSloError::InsufficientSamples {
            observed: 10,
            required: 100,
        })
    );
    Ok(())
}
