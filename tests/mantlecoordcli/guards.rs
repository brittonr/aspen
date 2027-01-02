struct HostFenceSpec<'a> {
    host: &'a str,
    generation: u64,
    plan_hex: &'a str,
    dec_hex: &'a str,
}

struct PlanDigest<'a>(&'a str);

fn seal_host_envelope(spec: HostFenceSpec<'_>) -> super::TestResult<Vec<u8>> {
    let payload = molten_preserves_core::model::PackedValue::symbol_record("mantle-gc-host-fence-v1", vec![
        molten_preserves_core::model::PackedValue::string("aspen.mantle.gc-host-fence.v1"),
        molten_preserves_core::model::PackedValue::string(spec.host),
        molten_preserves_core::model::PackedValue::from(spec.generation),
        molten_preserves_core::model::PackedValue::string(spec.plan_hex),
        molten_preserves_core::model::PackedValue::string(spec.dec_hex),
        molten_preserves_core::model::PackedValue::from(1000_u64),
    ]);
    Ok(molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: "aspen.mantle.gc-host-fence.v1",
            domain_tag: molten::mantle_coord::MANTLE_COORD_ENVELOPE_DOMAIN,
        },
        payload,
    )?
    .to_canonical_bytes())
}

fn verify_b3_plan_digest(b3_str: &str, raw_plan_digest: PlanDigest<'_>) -> super::TestResult {
    let raw_plan_digest = raw_plan_digest.0;
    let b3_plan_digest = format!("b3:{raw_plan_digest}");
    let double_b3_plan_digest = format!("b3:b3:{raw_plan_digest}");
    let upper_b3_plan_digest = format!("b3:{}", raw_plan_digest.to_uppercase());
    let b3_json = super::run_molten_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            b3_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            &b3_plan_digest,
            "--evict",
            "/nix/store/zzz-reclaimable",
            "--now-ms",
            "1000",
            "--claim",
            "--json",
        ],
        "single b3: prefix on --plan-digest",
    )?;
    assert_eq!(b3_json["result"]["decision"], serde_json::json!("allow"));
    assert_eq!(b3_json["result"]["plan_digest_blake3"], serde_json::json!(raw_plan_digest));
    assert_eq!(b3_json["result"]["generation_fence"], serde_json::json!(1));

    for bad_digest in [double_b3_plan_digest.as_str(), "b3:", upper_b3_plan_digest.as_str()] {
        super::assert_molten_denied(
            &[
                "mantle-coord",
                "gc-plan-check",
                "--state-root",
                b3_str,
                "--host",
                "britton-desktop",
                "--plan-digest",
                bad_digest,
                "--evict",
                "/nix/store/zzz-reclaimable",
                "--now-ms",
                "2000",
                "--json",
            ],
            &format!("bad --plan-digest `{bad_digest}` must fail closed"),
        )?;
    }
    Ok(())
}

fn verify_b3_replay_bundle(b3_str: &str) -> super::TestResult {
    let raw_bundle = super::hex_digest("replay-bundle-b3");
    let b3_bundle = format!("b3:{raw_bundle}");
    let double_b3_bundle = format!("b3:b3:{raw_bundle}");
    let rec_json = super::run_molten_json(
        &[
            "mantle-coord",
            "replay-record",
            "--state-root",
            b3_str,
            "--replay-id",
            "b3-replay-1",
            "--schema",
            "aspen.mantle.flake-replay-index-entry.v1",
            "--host",
            "britton-desktop",
            "--repo",
            "OnixResearch/mantle",
            "--rev",
            "abc1234",
            "--target",
            ".#ci",
            "--bundle-blake3",
            &b3_bundle,
            "--ticket",
            "blob123456",
            "--now-ms",
            "3000",
            "--json",
        ],
        "single b3: prefix on --bundle-blake3",
    )?;
    assert_eq!(rec_json["record"]["bundle_blake3"], serde_json::json!(raw_bundle));

    super::assert_molten_denied(
        &[
            "mantle-coord",
            "replay-record",
            "--state-root",
            b3_str,
            "--replay-id",
            "b3-replay-2",
            "--schema",
            "aspen.mantle.flake-replay-index-entry.v1",
            "--host",
            "britton-desktop",
            "--repo",
            "OnixResearch/mantle",
            "--rev",
            "abc1234",
            "--target",
            ".#ci",
            "--bundle-blake3",
            &double_b3_bundle,
            "--ticket",
            "blob123456",
            "--now-ms",
            "3000",
            "--json",
        ],
        "double b3:b3: on --bundle-blake3 must fail closed",
    )
}

fn verify_host_validation(root: &std::path::Path, raw_plan_digest: &str) -> super::TestResult {
    let valid_decision = super::hex_digest("valid-decision-digest");
    let cases: [(&str, &str, Vec<u8>); 6] = [
        (
            "host-mismatch",
            "aspen1.preserves",
            seal_host_envelope(HostFenceSpec {
                host: "other-host",
                generation: 1,
                plan_hex: raw_plan_digest,
                dec_hex: &valid_decision,
            })?,
        ),
        ("corrupt-bytes", "aspen1.preserves", b"{not valid preserves".to_vec()),
        (
            "zero-fence",
            "aspen1.preserves",
            seal_host_envelope(HostFenceSpec {
                host: "aspen1",
                generation: 0,
                plan_hex: raw_plan_digest,
                dec_hex: &valid_decision,
            })?,
        ),
        (
            "bad-plan-digest",
            "aspen1.preserves",
            seal_host_envelope(HostFenceSpec {
                host: "aspen1",
                generation: 2,
                plan_hex: "not-64-hex",
                dec_hex: &valid_decision,
            })?,
        ),
        (
            "bad-decision-digest",
            "aspen1.preserves",
            seal_host_envelope(HostFenceSpec {
                host: "aspen1",
                generation: 2,
                plan_hex: raw_plan_digest,
                dec_hex: "DEAD",
            })?,
        ),
        ("legacy-json-fence", "aspen1.json", br#"{"schema":"aspen.mantle.gc-host-fence.v1"}"#.to_vec()),
    ];

    for (label, filename, body) in cases {
        let case_root = root.join(format!("fence-{label}"));
        let fences_dir = case_root.join("mantle-coord").join("gc-fences");
        std::fs::create_dir_all(&fences_dir)?;
        std::fs::write(fences_dir.join(filename), body)?;
        super::assert_molten_denied(
            &[
                "mantle-coord",
                "gc-plan-check",
                "--state-root",
                super::utf8_str(&case_root)?,
                "--host",
                "aspen1",
                "--plan-digest",
                raw_plan_digest,
                "--evict",
                "/nix/store/zzz",
                "--now-ms",
                "2000",
                "--json",
            ],
            &format!("bad host fence case `{label}` must fail closed"),
        )?;
    }
    Ok(())
}

fn verify_receipt_before_commit(root: &std::path::Path, raw_plan_digest: &str) -> super::TestResult {
    let order_root = root.join("receipt-order");
    let order_str = super::utf8_str(&order_root)?;
    let preview_json = super::run_molten_json(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            order_str,
            "--host",
            "aspen2",
            "--plan-digest",
            raw_plan_digest,
            "--evict",
            "/nix/store/zzz-order",
            "--now-ms",
            "4000",
            "--json",
        ],
        "preview gc-plan-check",
    )?;
    let expected_digest = preview_json["result"]["decision_digest_blake3"].as_str().ok_or("digest str")?;

    let receipts_dir = order_root.join("mantle-coord").join("gc-receipts");
    std::fs::create_dir_all(&receipts_dir)?;
    let decoy = root.join("receipt-decoy.preserves");
    std::fs::write(&decoy, b"{}")?;
    rustix::fs::symlink(&decoy, receipts_dir.join(format!("{expected_digest}.preserves")))?;

    super::assert_molten_denied(
        &[
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            order_str,
            "--host",
            "aspen2",
            "--plan-digest",
            raw_plan_digest,
            "--evict",
            "/nix/store/zzz-order",
            "--now-ms",
            "4000",
            "--claim",
            "--json",
        ],
        "symlinked receipt target must fail closed",
    )?;
    assert!(
        !order_root.join("mantle-coord").join("gc-fences").join("aspen2.preserves").exists(),
        "failed receipt write must never create or bump host GC fence"
    );
    Ok(())
}

#[test]
fn cli_b3_prefix_host_fence_validation_and_receipt_before_fence_ordering() -> super::TestResult {
    let tmp = tempfile::tempdir()?;
    let raw_plan_digest = super::hex_digest("mantle-store-gc-plan-b3");
    let b3_root = tmp.path().join("b3-state");
    let b3_str = super::utf8_str(&b3_root)?;

    verify_b3_plan_digest(b3_str, PlanDigest(&raw_plan_digest))?;
    verify_b3_replay_bundle(b3_str)?;
    verify_host_validation(tmp.path(), &raw_plan_digest)?;
    verify_receipt_before_commit(tmp.path(), &raw_plan_digest)
}
