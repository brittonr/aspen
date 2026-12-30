fn seed_nightly_and_skip_non_kvm(state_str: &str) -> super::super::TestResult {
    let _ = super::super::run_molten_json(
        &[
            "rising-tide",
            "schedule-set",
            "--state-root",
            state_str,
            "--schedule-id",
            "chaos-vm-nightly",
            "--profile",
            "chaoscontrol-vm-tier1",
            "--interval-secs",
            "7200",
            "--require-verify-kvm",
            "--require-arch",
            "x86_64-linux",
            "--next-due-unix",
            "2000",
            "--json",
        ],
        "schedule-set",
    )?;
    let non_kvm_json = super::super::run_molten_json(
        &[
            "rising-tide",
            "schedule-due",
            "--state-root",
            state_str,
            "--host",
            "britton-mac-pro",
            "--arch",
            "aarch64-darwin",
            "--now-unix",
            "2100",
            "--claim",
            "--json",
        ],
        "non-kvm due",
    )?;
    assert_eq!(non_kvm_json["evaluation"]["due"].as_array().ok_or("due")?.len(), 0);
    assert_eq!(non_kvm_json["evaluation"]["skipped"][0]["reason"], serde_json::json!("verify_kvm_disabled"));
    Ok(())
}

fn verify_kvm_exclusive_claim(state_str: &str) -> super::super::TestResult {
    let claim1_json = super::super::run_molten_json(
        &[
            "rising-tide",
            "schedule-due",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--arch",
            "x86_64-linux",
            "--verify-kvm",
            "--dev-kvm-present",
            "--now-unix",
            "2100",
            "--claim",
            "--json",
        ],
        "kvm claim 1",
    )?;
    assert_eq!(claim1_json["evaluation"]["due"].as_array().ok_or("due")?.len(), 1);
    assert_eq!(claim1_json["evaluation"]["due"][0]["generation_fence"], serde_json::json!(2));
    assert_eq!(claim1_json["evaluation"]["due"][0]["next_due_unix_secs"], serde_json::json!(9300));

    let claim2_json = super::super::run_molten_json(
        &[
            "rising-tide",
            "schedule-due",
            "--state-root",
            state_str,
            "--host",
            "aspen2",
            "--arch",
            "x86_64-linux",
            "--verify-kvm",
            "--dev-kvm-present",
            "--now-unix",
            "2100",
            "--claim",
            "--json",
        ],
        "kvm claim 2",
    )?;
    assert_eq!(claim2_json["evaluation"]["due"].as_array().ok_or("due")?.len(), 0);
    assert_eq!(claim2_json["evaluation"]["skipped"][0]["reason"], serde_json::json!("not_yet_due"));
    Ok(())
}

pub(super) fn verify_claim_fencing(state_str: &str) -> super::super::TestResult {
    seed_nightly_and_skip_non_kvm(state_str)?;
    verify_kvm_exclusive_claim(state_str)
}
