//! A power loss that tears the ledger member of a heartbeat must not wedge later serve runs, which
//! re-import the same deterministic heartbeat values.

fn serve(
    root: &std::path::Path,
    ticks: u64,
) -> crate::failures::Result<super::super::super::vocabulary::outcomes::ControlServe> {
    super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(root, super::super::support::clock::ServeTiming {
            max_ticks: ticks,
            tick_interval_ms: super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        }),
        &super::super::support::clock::ManualWait::new(),
    )
}

fn ledger_member(root: &std::path::Path, artifact_ref: &str) -> std::path::PathBuf {
    let hex = crate::codec::content_ref_hex(artifact_ref).expect("content ref hex");
    root.join("ledger").join("content").join(format!("blake3_{hex}.bin"))
}

fn import_receipt(root: &std::path::Path, artifact_ref: &str) -> std::path::PathBuf {
    let stem = super::super::super::store::paths::ref_file_stem(artifact_ref);
    root.join("receipts").join(format!("ledger-import-{stem}.preserves"))
}

#[test]
fn serve_repairs_a_heartbeat_ledger_member_torn_by_power_loss() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-torn-heartbeat",
        node_id: "node:torn",
    });
    let first = serve(&root, 3).expect("serve before the power loss");
    assert_eq!(first.decision, "pass");
    let torn_ref = first.heartbeat_receipt_refs[1].clone();
    let member = ledger_member(&root, &torn_ref);
    let canonical = std::fs::read(&member).expect("heartbeat member");
    // The power loss left the member and its import receipt zero-length, as on the cohort member.
    std::fs::write(&member, b"").expect("tear ledger member");
    std::fs::write(import_receipt(&root, &torn_ref), b"").expect("tear import receipt");

    let second = serve(&root, 3).expect("serve after the power loss is not wedged by the torn member");
    assert_eq!(second.decision, "pass");
    assert_eq!(second.heartbeat_receipt_refs, first.heartbeat_receipt_refs, "each run re-imports the same values");
    assert_eq!(std::fs::read(&member).expect("repaired member"), canonical);
    let receipt = std::fs::read_to_string(import_receipt(&root, &torn_ref)).expect("import receipt");
    assert!(receipt.contains("torn-member-repair"), "{receipt}");
    assert!(receipt.contains("<torn-length 0>"), "{receipt}");
    let value = super::super::super::store::storage::read_ledger_artifact(&root, &torn_ref).expect("repaired readback");
    assert_eq!(crate::codec::canonical_hash(&value).expect("heartbeat ref"), torn_ref);
}

#[test]
fn serve_still_denies_a_heartbeat_member_holding_other_bytes() {
    // r[verify molten.artifacts.local_evidence_ledger.torn_member_repair]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-torn-foreign",
        node_id: "node:torn",
    });
    let first = serve(&root, 2).expect("first serve");
    let member = ledger_member(&root, &first.heartbeat_receipt_refs[0]);
    let foreign = crate::codec::canonical_bytes(&crate::codec::string("foreign")).expect("bytes");
    std::fs::write(&member, &foreign).expect("replace member");
    let error = serve(&root, 2).expect_err("a member holding another value is still denied");
    assert!(error.to_string().contains("contains corrupted bytes hashing to"), "{error}");
    assert_eq!(std::fs::read(&member).expect("member"), foreign, "the denied member is left as found");
}
