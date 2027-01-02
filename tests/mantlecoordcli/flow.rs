fn verify_lease_pin(state_root: &std::path::Path, state_str: &str) -> super::TestResult {
    let pin_json = super::run_molten_json(
        &[
            "mantle-coord",
            "lease-pin",
            "--state-root",
            state_str,
            "--lease-id",
            "fleet-build-42",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa-active-build",
            "--path",
            "/nix/store/bbb-toolchain",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "5000",
            "--json",
        ],
        "lease-pin",
    )?;
    assert_eq!(pin_json["envelope_encoding"], serde_json::json!("kamacite-preserves-packed-canonical-v2"));
    assert_eq!(pin_json["lease"]["lease_id"], serde_json::json!("fleet-build-42"));
    assert_eq!(pin_json["lease"]["expires_at_ms"], serde_json::json!(6000));
    let lease_file = state_root.join("mantle-coord").join("leases").join("fleet-build-42.preserves");
    assert!(lease_file.is_file(), "lease persisted as canonical Preserves v2 vein_envelope");
    let (_, decoded_lease_env) = molten::mantle_coord::decode_gc_lease_envelope(&std::fs::read(&lease_file)?)?;
    assert_eq!(
        decoded_lease_env.envelope_digest().as_hex(),
        pin_json["envelope_digest_blake3"].as_str().ok_or("lease envelope digest")?
    );
    Ok(())
}

struct PlanDigest<'a>(&'a str);

struct ClaimPlans<'a> {
    first: &'a str,
    second: &'a str,
}

fn verify_active_lease_denial(
    state_root: &std::path::Path,
    state_str: &str,
    plan_digest_1: PlanDigest<'_>,
) -> super::TestResult {
    let plan_digest_1 = plan_digest_1.0;
    let blocked_json = super::run_molten_denied_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            plan_digest_1,
            "--evict",
            "/nix/store/aaa-active-build",
            "--evict",
            "/nix/store/zzz-stale",
            "--now-ms",
            "4000",
            "--claim",
            "--json",
        ],
        "active lease must block GC with non-zero exit",
    )?;
    assert_eq!(blocked_json["claimed"], serde_json::json!(false));
    assert_eq!(blocked_json["result"]["decision"], serde_json::json!("deny"));
    assert_eq!(blocked_json["result"]["conflicting_paths"], serde_json::json!(["/nix/store/aaa-active-build"]));
    assert_eq!(blocked_json["result"]["blocking_lease_ids"], serde_json::json!(["fleet-build-42"]));
    assert!(
        !state_root.join("mantle-coord").join("gc-fences").join("britton-desktop.preserves").exists(),
        "denied gc-plan-check must not write host fence"
    );
    Ok(())
}

fn verify_candidate_and_tcb_denials(state_str: &str, plan_digest_1: PlanDigest<'_>) -> super::TestResult {
    let plan_digest_1 = plan_digest_1.0;
    let cand_json = super::run_molten_denied_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            plan_digest_1,
            "--evict",
            "/nix/store/ccc-candidate-root",
            "--candidate-root",
            "/nix/store/ccc-candidate-root",
            "--now-ms",
            "4000",
            "--json",
        ],
        "unpromoted candidate root must block GC",
    )?;
    assert_eq!(cand_json["result"]["decision"], serde_json::json!("deny"));
    assert_eq!(cand_json["result"]["conflicting_paths"], serde_json::json!(["/nix/store/ccc-candidate-root"]));

    let tcb_json = super::run_molten_denied_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            plan_digest_1,
            "--evict",
            "/nix/store/ddd-onixos-rescue",
            "--evict",
            "/etc/onixos/fleet-tcb-ca-path",
            "--protected",
            "/nix/store/ddd-onixos-rescue",
            "--now-ms",
            "4000",
            "--json",
        ],
        "protected TCB/rescue paths must block GC",
    )?;
    assert_eq!(tcb_json["result"]["decision"], serde_json::json!("deny"));
    assert_eq!(tcb_json["result"]["conflicting_paths"].as_array().ok_or("conflicts")?.len(), 2);
    Ok(())
}

fn verify_gc_claims(state_str: &str, plans: ClaimPlans<'_>) -> super::TestResult {
    let ClaimPlans {
        first: plan_digest_1,
        second: plan_digest_2,
    } = plans;
    let allow_1_json = super::run_molten_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            plan_digest_1,
            "--evict",
            "/nix/store/aaa-active-build",
            "--now-ms",
            "6000",
            "--claim",
            "--json",
        ],
        "expired lease must allow GC",
    )?;
    assert_eq!(allow_1_json["claimed"], serde_json::json!(true));
    assert_eq!(allow_1_json["result"]["decision"], serde_json::json!("allow"));
    assert_eq!(allow_1_json["result"]["generation_fence"], serde_json::json!(1));
    let receipt_1_path = allow_1_json["receipt_path"].as_str().ok_or("receipt_path string")?;
    let fence_path = allow_1_json["fence_path"].as_str().ok_or("fence_path string")?;
    assert!(receipt_1_path.ends_with(".preserves"), "GC receipt persisted as .preserves v2 envelope");
    assert!(fence_path.ends_with(".preserves"), "host fence persisted as .preserves v2 envelope");
    assert!(std::path::Path::new(receipt_1_path).is_file(), "GC decision receipt written");
    assert!(std::path::Path::new(fence_path).is_file(), "host fence file written");
    let decoded_receipt = molten::mantle_coord::decode_gc_receipt_envelope(&std::fs::read(receipt_1_path)?)?;
    assert_eq!(
        decoded_receipt.decision_envelope.envelope_digest().as_hex(),
        allow_1_json["envelope_digest_blake3"].as_str().ok_or("decision envelope digest")?
    );

    let allow_2_json = super::run_molten_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            plan_digest_2,
            "--evict",
            "/nix/store/zzz-stale",
            "--now-ms",
            "6500",
            "--claim",
            "--json",
        ],
        "second claimed GC",
    )?;
    assert_eq!(allow_2_json["result"]["generation_fence"], serde_json::json!(2));
    Ok(())
}

#[test]
fn end_to_end_lease_pin_gc_plan_check_claim_and_replay_roundtrip() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let state_root = tmp.path().join("aspen-state");
    let state_str = super::utf8_str(&state_root)?;
    let plan_digest_1 = super::hex_digest("mantle-gc-plan-1");
    let plan_digest_2 = super::hex_digest("mantle-gc-plan-2");

    verify_lease_pin(&state_root, state_str)?;
    verify_active_lease_denial(&state_root, state_str, PlanDigest(&plan_digest_1))?;
    verify_candidate_and_tcb_denials(state_str, PlanDigest(&plan_digest_1))?;
    verify_gc_claims(state_str, ClaimPlans {
        first: &plan_digest_1,
        second: &plan_digest_2,
    })?;
    super::replay::verify_recording(state_str)?;
    super::replay::verify_filters(state_str)
}
