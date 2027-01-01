//! Blob-ref job preflight, status, and receipts, and sync plans and loopback sync receipts.

use super::*;

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn blob_ref_preflight_and_final_checks_reflect_flags() {
    let admitted = submission();
    let (preflight, diagnostics) = blob_ref_preflight(&admitted).expect("preflight");
    assert!(diagnostics.is_empty());
    assert!(preflight.has_policy);
    assert!(preflight.has_supported_handler);
    let bare = BlobRefSubmission {
        policy_refs: Vec::new(),
        effect_manifest_refs: Vec::new(),
        handler_profile: "remote-v2".into(),
        ..admitted
    };
    let (preflight, diagnostics) = blob_ref_preflight(&bare).expect("preflight");
    assert_eq!(
        diagnostics,
        ids(&[
            "job ref submission missing policy refs",
            "job ref submission missing effect manifest refs",
            "unsupported job ref handler profile remote-v2",
        ])
    );
    let checks = blob_ref_final_checks(BlobRefFinalChecksInput {
        preflight,
        is_content_verified: true,
        has_output: false,
        has_pins: true,
        has_cleanup: false,
    });
    let failed = checks.iter().filter(|(_, status)| *status == "fail").map(|(name, _)| *name).collect::<Vec<_>>();
    let expected = [
        "provenance-policy",
        "effect-admission-policy",
        "local-worker-handler",
        "output-content-ref",
        "cleanup-receipts",
    ];
    assert_eq!(failed, expected);
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn blob_ref_status_and_receipt_parse_back() {
    let submission = submission();
    let manifest = refs(&["manifest"]);
    let status_value = blob_ref_status_value(&submission, "complete", &manifest, &[]).expect("status");
    let status = fields(&status_value, "job-ref-status-v1", 8);
    assert!(record_ref_sequence(&status[6], "refs").expect("refs").contains(&submission.executable.content_ref));
    let state = refusal(blob_ref_status_value(&submission, "paused", &[], &[]));
    assert_eq!(state, "unsupported job ref status state paused");
    let put = content_ref("put");
    let status_refs = vec![canonical_hash(&status_value)];
    let input = BlobRefReceiptValueInput {
        decision: "pass",
        submission: &submission,
        status_refs: &status_refs,
        verify_refs: &[],
        fetch_refs: &[],
        pin_refs: &refs(&["pin"]),
        cleanup_refs: &[],
        output_manifest_ref: Some(&manifest[0]),
        output_put_ref: Some(&put),
        diagnostics: &[],
        checks: &[("content-refs-only", "pass"), ("no-inline-large-bytes", "pass")],
    };
    let receipt = parse_blob_ref_receipt_value(&blob_ref_receipt_value(input).expect("receipt")).expect("parsed");
    assert_eq!(receipt.job_ref.as_deref(), Some("job-1"));
    assert_eq!(receipt.request_ref.as_ref(), Some(&submission.submission_ref));
    assert_eq!((receipt.output_refs, receipt.cache_ref), (manifest.clone(), Some(put.clone())));
    assert_eq!(receipt.input_refs, refs(&["input"]));
    let decision = refusal(blob_ref_receipt_value(BlobRefReceiptValueInput {
        decision: "maybe",
        ..input
    }));
    assert_eq!(decision, "unsupported job worker decision maybe");
    let unchecked = blob_ref_receipt_value(BlobRefReceiptValueInput { checks: &[], ..input }).expect("receipt");
    assert_eq!(refusal(parse_blob_ref_receipt_value(&unchecked)), "job ref receipt missing content-refs-only check");
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn sync_plan_and_receipt_bind_their_refs() {
    let value = sync_request_value(SyncRequestValueInput {
        job_ref: &content_ref("job"),
        stage_ids: &ids(&["a"]),
        target_peer: "peer-b",
        policy_refs: &[],
        capability_refs: &[],
        evidence_refs: &[],
    })
    .expect("sync request");
    let request = parse_sync_request_value(&value).expect("parsed sync request");
    let closure = refs(&["root", "dependency"]);
    let plan = sync_plan_value(SyncPlanValueInput {
        request: &request,
        root_refs: &refs(&["root"]),
        closure_refs: &closure,
        missing_refs: &refs(&["dependency"]),
    });
    let plan_fields = fields(&plan, "job-sync-plan-v1", 9);
    assert_eq!(record_ref_sequence(&plan_fields[5], "closure").expect("closure"), closure);
    let plan_ref = canonical_hash(&plan);
    let input = SyncReceiptValueInput {
        request: &request,
        plan_ref: &plan_ref,
        closure_refs: &closure,
        decision: "pass",
        installed_refs: &refs(&["dependency"]),
        already_present_refs: &refs(&["root"]),
        provenance_receipt_refs: &[],
        diagnostics: &[],
    };
    let clean = sync_receipt_value(input).expect("receipt");
    let receipt = fields(&clean, "job-sync-receipt-v1", 12);
    assert!(record_ref_sequence(&receipt[10], "refs").expect("refs").contains(&plan_ref));
    assert!(check_pairs(&receipt[11]).iter().all(|(_, status)| status == "pass"));
    let noisy = sync_receipt_value(SyncReceiptValueInput {
        decision: "deny",
        diagnostics: &ids(&["denied"]),
        ..input
    });
    let noisy = noisy.expect("receipt");
    let failed = check_pairs(&fields(&noisy, "job-sync-receipt-v1", 12)[11]);
    assert_eq!(failed.iter().filter(|(_, status)| status == "fail").count(), 3);
}
