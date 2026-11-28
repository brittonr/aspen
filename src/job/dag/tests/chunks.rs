//! Blob-ref job submissions: content-ref-only payloads, the local worker, verification before run,
//! and receipts.

use super::*;

#[test]
// r[verify molten.blob_ref_jobs.payload_model]
// r[verify molten.blob_ref_jobs.local_worker]
// r[verify molten.blob_ref_jobs.content_verification]
// r[verify molten.blob_ref_jobs.provenance_policy]
// r[verify molten.blob_ref_jobs.retention_pins]
// r[verify molten.blob_ref_jobs.receipts]
// r[verify molten.blob_ref_jobs.local_tests]
fn blob_ref_job_submission_worker_verifies_and_outputs_manifest() {
    let root = temp_dir("job-ref-worker");
    let chunks = root.join("chunks");
    let ledger = root.join("ledger");
    let executable = crate::chunk_store::put_bytes(&chunks, "job-executable", b"echo", DEFAULT_FIXED_V1_CHUNK_SIZE)
        .expect("put executable");
    let input =
        crate::chunk_store::put_bytes(&chunks, "job-input", b"hello", DEFAULT_FIXED_V1_CHUNK_SIZE).expect("put input");
    let operation_id = local_ref("job-ref-operation", "one");
    let policy_ref = local_ref("job-ref-policy", "one");
    let provenance_ref = local_ref("job-ref-provenance", "one");
    let effect_ref = local_ref("job-ref-effect", "one");
    let authority_ref = local_ref("job-ref-authority", "one");
    let submission_value = job_ref_submission_value(BlobRefJobSubmissionValueInput {
        job_id: "job-ref-worker",
        operation_id: &operation_id,
        executable: JobContentRef {
            content_ref: executable.manifest_ref.clone(),
            size: executable.total_len,
            format: "elf-executable".to_string(),
            schema_ref: None,
        },
        inputs: vec![JobContentRef {
            content_ref: input.manifest_ref.clone(),
            size: input.total_len,
            format: "bytes".to_string(),
            schema_ref: None,
        }],
        output_mode: "chunk-manifest",
        input_schema_refs: &[],
        output_schema_refs: &[],
        effect_manifest_refs: std::slice::from_ref(&effect_ref),
        handler_profile: "local-echo-v1",
        context_ref: &authority_ref,
        policy_refs: std::slice::from_ref(&policy_ref),
        provenance_refs: std::slice::from_ref(&provenance_ref),
        evidence_refs: &[],
    })
    .expect("submission value");
    let parsed_submission = parse_job_ref_submission_value(&submission_value).expect("parse submission");
    assert_eq!(parsed_submission.inputs.len(), 1);
    let executed = execute_blob_ref_job(BlobRefJobExecuteInput {
        chunk_root: &chunks,
        submission_value: &submission_value,
        ledger_root: Some(&ledger),
    })
    .expect("execute blob ref job");
    assert_eq!(executed.decision, "pass");
    let output_ref = executed.output_manifest_ref.as_deref().expect("output ref");
    let output = crate::chunk_store::read_object(&chunks, output_ref).expect("read output");
    assert_eq!(output.bytes, b"hello");
    let receipt = parse_blob_ref_job_receipt_value(&executed.receipt_value).expect("parse receipt");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(receipt.output_refs, vec![output_ref.to_string()]);
    assert!(
        crate::ledger::list_artifacts(&ledger)
            .expect("ledger artifacts")
            .iter()
            .any(|artifact| artifact.artifact_kind == "job-ref-receipt")
    );
}

#[test]
fn blob_ref_job_submission_denies_missing_ref_before_run() {
    let root = temp_dir("job-ref-missing");
    let chunks = root.join("chunks");
    let executable = crate::chunk_store::put_bytes(&chunks, "job-executable", b"echo", DEFAULT_FIXED_V1_CHUNK_SIZE)
        .expect("put executable");
    let operation_id = local_ref("job-ref-operation", "missing");
    let policy_ref = local_ref("job-ref-policy", "missing");
    let provenance_ref = local_ref("job-ref-provenance", "missing");
    let effect_ref = local_ref("job-ref-effect", "missing");
    let authority_ref = local_ref("job-ref-authority", "missing");
    let missing_ref = local_ref("job-ref-missing-input", "missing");
    let submission_value = job_ref_submission_value(BlobRefJobSubmissionValueInput {
        job_id: "job-ref-missing",
        operation_id: &operation_id,
        executable: JobContentRef {
            content_ref: executable.manifest_ref.clone(),
            size: executable.total_len,
            format: "elf-executable".to_string(),
            schema_ref: None,
        },
        inputs: vec![JobContentRef {
            content_ref: missing_ref,
            size: 5,
            format: "bytes".to_string(),
            schema_ref: None,
        }],
        output_mode: "chunk-manifest",
        input_schema_refs: &[],
        output_schema_refs: &[],
        effect_manifest_refs: std::slice::from_ref(&effect_ref),
        handler_profile: "local-echo-v1",
        context_ref: &authority_ref,
        policy_refs: std::slice::from_ref(&policy_ref),
        provenance_refs: std::slice::from_ref(&provenance_ref),
        evidence_refs: &[],
    })
    .expect("submission value");
    let executed = execute_blob_ref_job(BlobRefJobExecuteInput {
        chunk_root: &chunks,
        submission_value: &submission_value,
        ledger_root: None,
    })
    .expect("deny execution still emits receipt");
    assert_eq!(executed.decision, "deny");
    assert!(executed.output_manifest_ref.is_none());
    assert!(!executed.diagnostics.is_empty());
    let receipt = parse_blob_ref_job_receipt_value(&executed.receipt_value).expect("parse deny receipt");
    assert_eq!(receipt.decision, "deny");
}

#[test]
fn blob_ref_job_submission_rejects_malformed_content_refs() {
    let operation_id = local_ref("job-ref-operation", "malformed");
    let authority_ref = local_ref("job-ref-authority", "malformed");
    for invalid in [
        "blake3:fixture",
        "blake3:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeg",
    ] {
        let error = job_ref_submission_value(BlobRefJobSubmissionValueInput {
            job_id: "job-ref-malformed",
            operation_id: &operation_id,
            executable: JobContentRef {
                content_ref: invalid.to_string(),
                size: 4,
                format: "elf-executable".to_string(),
                schema_ref: None,
            },
            inputs: Vec::new(),
            output_mode: "chunk-manifest",
            input_schema_refs: &[],
            output_schema_refs: &[],
            effect_manifest_refs: &[],
            handler_profile: "local-echo-v1",
            context_ref: &authority_ref,
            policy_refs: &[],
            provenance_refs: &[],
            evidence_refs: &[],
        })
        .expect_err("malformed executable ref denied");
        assert!(error.to_string().contains("canonical blake3 content ref"), "unexpected error: {error}");
    }
}

#[test]
// r[verify molten.blob_ref_jobs.no_inline_large_bytes]
fn blob_ref_job_submission_rejects_inline_large_bytes() {
    let operation_id = local_ref("job-ref-operation", "inline");
    let authority_ref = local_ref("job-ref-authority", "inline");
    let value = crate::preserves_rail::record("job-ref-submission-v1", vec![
        crate::preserves_rail::string(crate::preserves_rail::JOB_REF_SUBMISSION_SCHEMA),
        crate::preserves_rail::record("job-id", vec![crate::preserves_rail::string("job-ref-inline")]),
        crate::preserves_rail::record("operation-id", vec![crate::preserves_rail::string(&operation_id)]),
        crate::preserves_rail::record("executable", vec![crate::preserves_rail::record("inline-bytes", vec![
            crate::preserves_rail::string("not-a-content-ref"),
        ])]),
        crate::preserves_rail::record("inputs", vec![crate::preserves_rail::sequence(vec![])]),
        crate::preserves_rail::record("output-mode", vec![crate::preserves_rail::string("chunk-manifest")]),
        crate::preserves_rail::record("input-schemas", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("output-schemas", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("effects", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("handler-profile", vec![crate::preserves_rail::string("local-echo-v1")]),
        crate::preserves_rail::record("authority", vec![crate::preserves_rail::string(&authority_ref)]),
        crate::preserves_rail::record("policy", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("provenance", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("evidence", vec![refs_sequence(&[])]),
        checks_value(&["content-refs-only", "no-inline-large-bytes"]),
    ]);
    assert!(
        parse_job_ref_submission_value(&value)
            .expect_err("inline bytes rejected")
            .to_string()
            .contains("inline")
    );
}

// Each case stores chunks and runs a full blob-ref job submission and pin lifecycle, about 35 s per
// case (143 s for 4 cases in isolation). Hegel's TooSlow check (fewer than 10 valid cases in 30 s)
// was therefore inherent. The run is bounded explicitly instead: 2 derandomized cases with TooSlow
// suppressed. Every case checks all three inline tokens, which costs no storage I/O, so the bound
// limits only the storage lifecycle.
#[hegel::test(
    test_cases = 2,
    derandomize = true,
    database = None,
    suppress_health_check = [hegel::HealthCheck::TooSlow]
)]
// r[verify molten.blob_ref_jobs.property_tests]
fn hegel_blob_ref_submission_rejects_inline_tokens_and_records_pin_lifecycle(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(10_000));
    let operation_id = test_ref(&format!("job-ref-hegel-operation-{salt}"));
    let authority_ref = test_ref(&format!("job-ref-hegel-authority-{salt}"));
    for token in ["inline-bytes", "inline-executable", "inline-dataset"] {
        let inline_value = inline_token_submission_value(salt, token, &operation_id, &authority_ref);
        let error = parse_job_ref_submission_value(&inline_value).expect_err("inline token must be rejected");
        assert!(error.to_string().contains(&format!("found inline token {token}")), "{error}");
    }

    let root = temp_dir(&format!("job-ref-hegel-{salt}"));
    let chunks = root.join("chunks");
    let executable = crate::chunk_store::put_bytes(&chunks, "job-executable", b"echo", DEFAULT_FIXED_V1_CHUNK_SIZE)
        .expect("put executable");
    let input_bytes = format!("input-{salt}");
    let input =
        crate::chunk_store::put_bytes(&chunks, "job-input", input_bytes.as_bytes(), DEFAULT_FIXED_V1_CHUNK_SIZE)
            .expect("put input");
    let policy_ref = test_ref(&format!("job-ref-hegel-policy-{salt}"));
    let provenance_ref = test_ref(&format!("job-ref-hegel-provenance-{salt}"));
    let effect_ref = test_ref(&format!("job-ref-hegel-effect-{salt}"));
    let submission_value = job_ref_submission_value(BlobRefJobSubmissionValueInput {
        job_id: &format!("job-ref-hegel-{salt}"),
        operation_id: &operation_id,
        executable: JobContentRef {
            content_ref: executable.manifest_ref.clone(),
            size: executable.total_len,
            format: "elf-executable".to_string(),
            schema_ref: None,
        },
        inputs: vec![JobContentRef {
            content_ref: input.manifest_ref.clone(),
            size: input.total_len,
            format: "bytes".to_string(),
            schema_ref: None,
        }],
        output_mode: "chunk-manifest",
        input_schema_refs: &[],
        output_schema_refs: &[],
        effect_manifest_refs: std::slice::from_ref(&effect_ref),
        handler_profile: "local-echo-v1",
        context_ref: &authority_ref,
        policy_refs: std::slice::from_ref(&policy_ref),
        provenance_refs: std::slice::from_ref(&provenance_ref),
        evidence_refs: &[],
    })
    .expect("submission");
    let executed = execute_blob_ref_job(BlobRefJobExecuteInput {
        chunk_root: &chunks,
        submission_value: &submission_value,
        ledger_root: None,
    })
    .expect("execute");
    assert_eq!(executed.decision, "pass");
    let receipt_text = crate::preserves_rail::to_text(&executed.receipt_value).expect("receipt text");
    assert!(receipt_text.contains("content-verification-before-run"));
    assert!(receipt_text.contains("retention-pins"));
    assert!(receipt_text.contains("cleanup-receipts"));
}
