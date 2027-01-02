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
pub(super) struct ContentReceipts {
    pub(super) verify_refs: Vec<String>,
    pub(super) fetch_refs: Vec<String>,
    pub(super) pin_refs: Vec<String>,
}

/// What a run has recorded so far: its statuses, content receipts and diagnostics.
pub(super) struct Progress {
    pub(super) submission: super::super::BlobRefJobSubmission,
    pub(super) status_values: Vec<super::super::IoValue>,
    pub(super) receipts: ContentReceipts,
    pub(super) diagnostics: Vec<String>,
}

impl Progress {
    pub(super) fn record(
        &mut self,
        state: &str,
        output_refs: &[String],
        checks: &[(&str, &str)],
    ) -> super::super::Result<()> {
        let value = molten_job_dag_core::outcomes::blob_ref_status_value(&self.submission, state, output_refs, checks)
            .map_err(super::super::bridge::convert::denied)?;
        push_ref(&mut self.status_values, super::super::bridge::convert::shell(value)?, STATUS_VALUES_LABEL)
    }
}

struct FetchOutcome {
    content_refs: Vec<super::super::ArtifactContentRef>,
    input_bytes: Vec<Vec<u8>>,
    diagnostics: Vec<String>,
    is_content_verified: bool,
}

pub(super) struct StoredOutput {
    pub(super) manifest_ref: String,
    pub(super) put_ref: String,
}

pub(super) struct FinishInput<'a> {
    pub(super) ledger_root: Option<&'a super::super::FilePath>,
    pub(super) output: Option<StoredOutput>,
    pub(super) cleanup_refs: Vec<String>,
    pub(super) preflight: Preflight,
    pub(super) is_content_verified: bool,
    pub(super) has_preliminary_pass: bool,
}

// r[impl molten.blob_ref_jobs.local_worker]
// r[impl molten.blob_ref_jobs.retention_pins]
// r[impl molten.blob_ref_jobs.local_tests]
// r[impl molten.blob_ref_jobs.property_tests]
pub fn execute_blob_ref_job(input: BlobRefJobExecuteInput<'_>) -> super::super::Result<BlobRefJobExecution> {
    let submission = super::super::parse_job_ref_submission_value(input.submission_value)?;
    let (preflight, diagnostics) = molten_job_dag_core::outcomes::blob_ref_preflight(&submission)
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
    debug_assert_eq!(output.is_some(), has_preliminary_pass);
    debug_assert!(!progress.status_values.is_empty());
    super::settle::finish_run(progress, FinishInput {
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
                push_error_diagnostic(&mut diagnostics, &error)?;
            }
        }
    }
    debug_assert_eq!(content_refs.len(), submission.inputs.len().saturating_add(1));
    debug_assert!(input_bytes.len() <= submission.inputs.len());
    Ok(FetchOutcome {
        content_refs,
        input_bytes,
        diagnostics,
        is_content_verified,
    })
}

fn push_error_diagnostic(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    error: &super::super::Failure,
) -> super::super::Result<()> {
    push_ref(diagnostics, error.to_string(), DIAGNOSTICS_LABEL)
}

// r[impl molten.blob_ref_jobs.content_verification]
fn fetch_verified(
    chunk_root: &super::super::FilePath,
    content: &super::super::ArtifactContentRef,
    receipts: &mut ContentReceipts,
) -> super::super::Result<Vec<u8>> {
    let manifest = crate::blocks::read_manifest(chunk_root, &content.content_ref)?;
    if manifest.total_len != content.size_bytes {
        return Err(super::super::Failure::invalid_harness(format!(
            "job content {} size hint {} does not match manifest length {}",
            content.content_ref, content.size_bytes, manifest.total_len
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
        return Err(super::super::Failure::invalid_harness(format!("unsupported job ref handler profile {profile}")));
    }
    let total_len = input_bytes.iter().try_fold(0usize, |sum, bytes| {
        super::super::bridge::fields::checked_count_sum(
            super::super::bridge::fields::CountAddends {
                left: sum,
                right: bytes.len(),
            },
            super::super::bridge::fields::CountLimit(MAX_OUTPUT_BYTES),
            "job ref output bytes",
        )
    })?;
    let mut output = Vec::with_capacity(total_len);
    for bytes in input_bytes {
        output.extend_from_slice(bytes);
    }
    debug_assert_eq!(output.len(), total_len);
    debug_assert!(output.len() <= MAX_OUTPUT_BYTES);
    Ok(output)
}

fn cleanup_content(
    chunk_root: &super::super::FilePath,
    content_refs: &[super::super::ArtifactContentRef],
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
