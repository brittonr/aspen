//! End-to-end conformance and Hegel property tests for continuous read-only eBPF auto-containment,
//! digest-pinned protected rescue allowlist exemption (all 7 entries), anti-evasion against
//! spoofed unit names, redacted `ReplayComplete` forensic capsule capture, and direct
//! `molten-retention-core` GC-root pinning (`Zero-Trust t11`, `t12`).
// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]

mod denials;
mod helpers;
mod properties;

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn end_to_end_forensic_capsule_seals_pins_and_blocks_unit_name_evasion() -> core::result::Result<(), String> {
    let policy = helpers::sample_policy()?;
    let attack = helpers::rogue_attack_observation();
    let plan = helpers::evaluate_plan(&policy, &attack)?;
    let sealed =
        helpers::seal_default(&policy, &attack, &plan, 9).map_err(|err| format!("forensic capsule seals: {err}"))?;

    assert!(!sealed.contains_raw_secrets_or_cmdline);
    let rendered = format!("{sealed:?}");
    assert!(!rendered.contains("SUPER_SECRET_VALUE"));
    assert!(!rendered.contains("BEGIN PRIVATE KEY"));
    assert!(!rendered.contains("/tmp/dropper"));

    helpers::assert_pinned_and_roundtrips(&sealed)?;
    helpers::assert_spoofed_getty_does_not_evade(&policy)?;
    Ok(())
}
