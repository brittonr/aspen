fn verify_deny_then_emit_phys(ctx: super::super::SignedContext<'_>) -> super::super::TestResult {
    let super::super::SignedContext {
        state_str,
        candidate_gen,
        signer_pubkey,
    } = ctx;
    let deny_verdict = super::super::run_molten_denied_json(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            signer_pubkey,
            "--now-unix",
            "2100",
            "--json",
        ],
        "promote-check must exit non-zero on deny",
    )?;
    assert_eq!(deny_verdict["allowed"], serde_json::json!(false));
    assert_eq!(deny_verdict["decision"], serde_json::json!("deny"));

    let _ = super::super::run_molten_json(
        &[
            "rising-tide",
            "emit",
            "--state-root",
            state_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "verified",
            "--non-claim",
            "single-node physical host check; does not claim multi-host failover",
            "--ttl-secs",
            "3600",
            "--recorded-at-unix",
            "2010",
            "--json",
        ],
        "emit phys",
    )?;
    Ok(())
}

fn verify_allow_then_expire(ctx: super::super::SignedContext<'_>) -> super::super::TestResult {
    let super::super::SignedContext {
        state_str,
        candidate_gen,
        signer_pubkey,
    } = ctx;
    let allow_verdict = super::super::run_molten_json(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            signer_pubkey,
            "--now-unix",
            "2100",
            "--json",
        ],
        "promote-check allow",
    )?;
    assert_eq!(allow_verdict["allowed"], serde_json::json!(true));
    assert_eq!(allow_verdict["decision"], serde_json::json!("allow"));

    super::super::assert_molten_denied(
        &[
            "rising-tide",
            "promote-check",
            "--state-root",
            state_str,
            "--candidate-gen",
            candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            signer_pubkey,
            "--now-unix",
            "9000",
            "--json",
        ],
        "expired TTL must deny",
    )
}

pub(super) fn verify_transitions(ctx: super::super::SignedContext<'_>) -> super::super::TestResult {
    verify_deny_then_emit_phys(ctx)?;
    verify_allow_then_expire(ctx)
}
