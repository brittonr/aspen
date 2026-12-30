//! Blob-ref jobs on the local worker: a submission names its executable and inputs by chunk-store
//! content refs; the worker verifies, reads and pins each one, runs the submission's profile over
//! the input bytes, stores and pins the output, unpins the content, and records the statuses and
//! receipt of the run, importing them into the ledger when one is given.

type Preflight = molten_job_dag_core::outcomes::Preflight;

const STATUS_VALUES_LABEL: &str = "job ref status values";
const DIAGNOSTICS_LABEL: &str = "job ref diagnostics";
const LOCAL_ECHO_PROFILE: &str = "local-echo-v1";
const MAX_OUTPUT_BYTES: usize =
    super::super::bridge::fields::MAX_JOB_STAGE_VALUES * super::super::bridge::fields::MAX_JOB_STAGE_VALUES;
const MAX_REFS: usize = super::super::bridge::fields::MAX_JOB_REFS;
const RESULT_KIND: &str = "job-ref-result";
const CHUNK_SIZE: u64 = crate::blocks::DEFAULT_FIXED_V1_CHUNK_SIZE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobRefJobExecution {
    pub submission: super::super::BlobRefJobSubmission,
    pub decision: String,
    pub status_values: Vec<super::super::IoValue>,
    pub output_manifest_ref: Option<String>,
    pub receipt_ref: String,
    pub receipt_value: super::super::IoValue,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct BlobRefJobExecuteInput<'a> {
    pub chunk_root: &'a super::super::FilePath,
    pub submission_value: &'a super::super::IoValue,
    pub ledger_root: Option<&'a super::super::FilePath>,
}

/// The chunk-store receipt refs a run collects: verification, reads, and retention pins.
#[derive(Default)]
struct ContentReceipts {
    verify_refs: Vec<String>,
    fetch_refs: Vec<String>,
    pin_refs: Vec<String>,
}

/// What a run has recorded so far: its statuses, content receipts and diagnostics.
struct Progress {
    submission: super::super::BlobRefJobSubmission,
    status_values: Vec<super::super::IoValue>,
    receipts: ContentReceipts,
    diagnostics: Vec<String>,
}

impl Progress {
    fn record(&mut self, state: &str, output_refs: &[String], checks: &[(&str, &str)]) -> super::super::Result<()> {
        let value =
            molten_job_dag_core::outcomes::blob_ref_job_status_value(&self.submission, state, output_refs, checks)
                .map_err(super::super::bridge::convert::denied)?;
        push_ref(&mut self.status_values, super::super::bridge::convert::shell(value)?, STATUS_VALUES_LABEL)
    }
}

struct FetchOutcome {
    content_refs: Vec<super::super::JobContentRef>,
    input_bytes: Vec<Vec<u8>>,
    diagnostics: Vec<String>,
    is_content_verified: bool,
}

struct StoredOutput {
    manifest_ref: String,
    put_ref: String,
}

struct FinishInput<'a> {
    ledger_root: Option<&'a super::super::FilePath>,
    output: Option<StoredOutput>,
    cleanup_refs: Vec<String>,
    preflight: Preflight,
    is_content_verified: bool,
    has_preliminary_pass: bool,
}

// r[impl molten.blob_ref_jobs.local_worker]
// r[impl molten.blob_ref_jobs.retention_pins]
// r[impl molten.blob_ref_jobs.local_tests]
// r[impl molten.blob_ref_jobs.property_tests]
pub fn execute_blob_ref_job(input: BlobRefJobExecuteInput<'_>) -> super::super::Result<BlobRefJobExecution> {
    let submission = super::super::parse_job_ref_submission_value(input.submission_value)?;
    let (preflight, diagnostics) = molten_job_dag_core::outcomes::blob_ref_job_preflight(&submission)
        .map_err(super::super::bridge::convert::denied)?;
    let mut progress = Progress {
        submission,
        status_values: Vec::new(),
        receipts: ContentReceipts::default(),
        diagnostics,
    };
    progress.record("queued", &[], &[("submission-valid", "pass")])?;
    progress.record("fetching", &[], &[("content-fetch-started", "pass")])?;
    let fetched = fetch_content(input.chunk_root, &progress.submission, &mut progress.receipts)?;
    for diagnostic in fetched.diagnostics {
        push_ref(&mut progress.diagnostics, diagnostic, DIAGNOSTICS_LABEL)?;
    }
    let has_preliminary_pass = is_admitted(preflight) && fetched.is_content_verified;
    let output = if has_preliminary_pass {
        Some(run_output(input.chunk_root, &fetched.input_bytes, &mut progress)?)
    } else {
        None
    };
    let cleanup_refs = cleanup_content(input.chunk_root, &fetched.content_refs)?;
    finish_run(progress, FinishInput {
        ledger_root: input.ledger_root,
        output,
        cleanup_refs,
        preflight,
        is_content_verified: fetched.is_content_verified,
        has_preliminary_pass,
    })
}

fn push_ref<T>(values: &mut impl crate::bounded::VecSink<T>, value: T, label: &str) -> super::super::Result<()> {
    super::super::bridge::fields::push_bounded(values, value, MAX_REFS, label)
}

/// Whether the preflight admits policy, provenance, effect manifest, output mode and profile.
fn is_admitted(preflight: Preflight) -> bool {
    let has_authority = preflight.has_policy && preflight.has_provenance && preflight.has_effect_manifest;
    has_authority && preflight.has_supported_output_mode && preflight.has_supported_handler
}

fn fetch_content(
    chunk_root: &super::super::FilePath,
    submission: &super::super::BlobRefJobSubmission,
    receipts: &mut ContentReceipts,
) -> super::super::Result<FetchOutcome> {
    let mut content_refs = vec![submission.executable.clone()];
    super::super::bridge::fields::extend_cloned_bounded(
        &mut content_refs,
        &submission.inputs,
        MAX_REFS,
        "job ref content refs",
    )?;
    let mut input_bytes = Vec::with_capacity(submission.inputs.len());
    let mut diagnostics = Vec::new();
    let mut is_content_verified = true;
    for (content_index, content) in content_refs.iter().enumerate() {
        match fetch_verified(chunk_root, content, receipts) {
            Ok(bytes) if content_index > 0 => push_ref(&mut input_bytes, bytes, "job ref input byte sets")?,
            Ok(_) => {}
            Err(error) => {
                is_content_verified = false;
                push_ref(&mut diagnostics, error.to_string(), DIAGNOSTICS_LABEL)?;
            }
        }
    }
    Ok(FetchOutcome {
        content_refs,
        input_bytes,
        diagnostics,
        is_content_verified,
    })
}

// r[impl molten.blob_ref_jobs.content_verification]
fn fetch_verified(
    chunk_root: &super::super::FilePath,
    content: &super::super::JobContentRef,
    receipts: &mut ContentReceipts,
) -> super::super::Result<Vec<u8>> {
    let manifest = crate::blocks::read_manifest(chunk_root, &content.content_ref)?;
    if manifest.total_len != content.size {
        return Err(super::super::MoltenError::invalid_harness(format!(
            "job content {} size hint {} does not match manifest length {}",
            content.content_ref, content.size, manifest.total_len
        )));
    }
    let verify = crate::blocks::verify_manifest(chunk_root, &content.content_ref)?;
    let verify_ref = crate::codec::canonical_hash(&verify.receipt_value)?;
    push_ref(&mut receipts.verify_refs, verify_ref, "job ref verify refs")?;
    let read = crate::blocks::read_object(chunk_root, &content.content_ref)?;
    let fetch_ref = crate::codec::canonical_hash(&read.receipt_value)?;
    push_ref(&mut receipts.fetch_refs, fetch_ref, "job ref fetch refs")?;
    let pin = crate::blocks::pin_manifest(chunk_root, &content.content_ref)?;
    let pin_ref = crate::codec::canonical_hash(&pin.receipt_value)?;
    push_ref(&mut receipts.pin_refs, pin_ref, "job ref pin refs")?;
    Ok(read.bytes)
}

/// Runs the profile, then stores, verifies and pins its output, recording both statuses.
fn run_output(
    chunk_root: &super::super::FilePath,
    input_bytes: &[Vec<u8>],
    progress: &mut Progress,
) -> super::super::Result<StoredOutput> {
    progress.record("running", &[], &[("content-verified-before-run", "pass")])?;
    let output_bytes = run_profile(&progress.submission, input_bytes)?;
    let put = crate::blocks::put_bytes(chunk_root, RESULT_KIND, &output_bytes, CHUNK_SIZE)?;
    let put_ref = crate::codec::canonical_hash(&put.receipt_value)?;
    let output_verify = crate::blocks::verify_manifest(chunk_root, &put.manifest_ref)?;
    let verify_ref = crate::codec::canonical_hash(&output_verify.receipt_value)?;
    let output_pin = crate::blocks::pin_manifest(chunk_root, &put.manifest_ref)?;
    let pin_ref = crate::codec::canonical_hash(&output_pin.receipt_value)?;
    let manifest_ref = put.manifest_ref;
    progress.record("result-ready", std::slice::from_ref(&manifest_ref), &[("output-content-ref", "pass")])?;
    push_ref(&mut progress.receipts.verify_refs, verify_ref, "job ref verify refs")?;
    push_ref(&mut progress.receipts.pin_refs, pin_ref, "job ref pin refs")?;
    Ok(StoredOutput { manifest_ref, put_ref })
}

/// The output bytes of the submission's profile over `input_bytes`.
fn run_profile(
    submission: &super::super::BlobRefJobSubmission,
    input_bytes: &[Vec<u8>],
) -> super::super::Result<Vec<u8>> {
    let profile = submission.handler_profile.as_str();
    if profile != LOCAL_ECHO_PROFILE {
        return Err(super::super::MoltenError::invalid_harness(format!(
            "unsupported job ref handler profile {profile}"
        )));
    }
    let total_len = input_bytes.iter().try_fold(0usize, |sum, bytes| {
        super::super::bridge::fields::checked_count_sum(sum, bytes.len(), MAX_OUTPUT_BYTES, "job ref output bytes")
    })?;
    let mut output = Vec::with_capacity(total_len);
    for bytes in input_bytes {
        output.extend_from_slice(bytes);
    }
    Ok(output)
}

fn cleanup_content(
    chunk_root: &super::super::FilePath,
    content_refs: &[super::super::JobContentRef],
) -> super::super::Result<Vec<String>> {
    let mut cleanup_refs = Vec::with_capacity(content_refs.len());
    for content in content_refs {
        let Ok(unpin) = crate::blocks::unpin_manifest(chunk_root, &content.content_ref) else {
            continue;
        };
        push_ref(&mut cleanup_refs, crate::codec::canonical_hash(&unpin.receipt_value)?, "job ref cleanup refs")?;
    }
    Ok(cleanup_refs)
}

fn finish_run(mut progress: Progress, input: FinishInput<'_>) -> super::super::Result<BlobRefJobExecution> {
    let (decision, state) = if input.has_preliminary_pass {
        ("pass", "complete")
    } else {
        ("deny", "failed")
    };
    let output_refs = match &input.output {
        Some(output) => std::slice::from_ref(&output.manifest_ref),
        None => &[],
    };
    progress.record(state, output_refs, &[("terminal-status", "pass")])?;
    let status_refs = progress
        .status_values
        .iter()
        .map(crate::codec::canonical_hash)
        .collect::<super::super::Result<Vec<_>>>()?;
    let checks = molten_job_dag_core::outcomes::blob_ref_job_final_checks(
        input.preflight,
        input.is_content_verified,
        input.output.is_some(),
        !progress.receipts.pin_refs.is_empty(),
        !input.cleanup_refs.is_empty(),
    );
    let receipt = molten_job_dag_core::outcomes::blob_ref_job_receipt_value(
        molten_job_dag_core::outcomes::BlobRefReceiptValueInput {
            decision,
            submission: &progress.submission,
            status_refs: &status_refs,
            verify_refs: &progress.receipts.verify_refs,
            fetch_refs: &progress.receipts.fetch_refs,
            pin_refs: &progress.receipts.pin_refs,
            cleanup_refs: &input.cleanup_refs,
            output_manifest_ref: input.output.as_ref().map(|output| output.manifest_ref.as_str()),
            output_put_ref: input.output.as_ref().map(|output| output.put_ref.as_str()),
            diagnostics: &progress.diagnostics,
            checks: &checks,
        },
    )
    .map_err(super::super::bridge::convert::denied)?;
    let receipt_value = super::super::bridge::convert::shell(receipt)?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    if let Some(ledger_root) = input.ledger_root {
        import_artifacts(ledger_root, &progress.status_values, &receipt_value)?;
    }
    Ok(BlobRefJobExecution {
        submission: progress.submission,
        decision: decision.to_string(),
        status_values: progress.status_values,
        output_manifest_ref: input.output.map(|output| output.manifest_ref),
        receipt_ref,
        receipt_value,
        diagnostics: progress.diagnostics,
    })
}

/// Imports every status and then the receipt into the ledger.
fn import_artifacts(
    ledger_root: &super::super::FilePath,
    statuses: &[super::super::IoValue],
    receipt_value: &super::super::IoValue,
) -> super::super::Result<()> {
    for status_value in statuses {
        crate::journal::import_artifact(ledger_root, status_value)?;
    }
    crate::journal::import_artifact(ledger_root, receipt_value)?;
    Ok(())
}
