//! `IOValue` faces of the kernel's job requests: output, sync, admission, and execution requests,
//! content refs, and blob-ref submissions.

type Kernel = molten_job_dag_core::denial::JobDagError;

fn denied(error: Kernel) -> super::MoltenError {
    super::convert::denied(error)
}

fn shell_value(
    value: molten_job_dag_core::denial::Result<molten_preserves_core::model::PackedValue>,
) -> super::Result<super::IoValue> {
    super::convert::shell(value.map_err(denied)?)
}

pub fn job_output_request_value(input: super::OutputRequestValueInput<'_>) -> super::Result<super::IoValue> {
    shell_value(molten_job_dag_core::intake::job_output_request_value(input))
}

pub fn parse_job_output_request_value(
    value: &super::IoValue,
    expected_dag_ref: &str,
) -> super::Result<super::JobOutputRequest> {
    let packed = super::convert::packed(value)?;
    let request =
        molten_job_dag_core::intake::parse_job_output_request_value(&packed, expected_dag_ref).map_err(denied)?;
    request.map_values(&mut super::convert::shell)
}

pub fn job_sync_request_value(input: super::SyncRequestValueInput<'_>) -> super::Result<super::IoValue> {
    shell_value(molten_job_dag_core::intake::job_sync_request_value(input))
}

pub fn parse_job_sync_request_value(value: &super::IoValue) -> super::Result<super::JobSyncRequest> {
    let packed = super::convert::packed(value)?;
    let request = molten_job_dag_core::intake::parse_job_sync_request_value(&packed).map_err(denied)?;
    request.map_values(&mut super::convert::shell)
}

pub fn job_admission_request_value(input: super::AdmissionRequestValueInput<'_>) -> super::Result<super::IoValue> {
    shell_value(molten_job_dag_core::intake::job_admission_request_value(input))
}

pub fn parse_job_admission_request_value(value: &super::IoValue) -> super::Result<super::JobAdmissionRequest> {
    let packed = super::convert::packed(value)?;
    let request = molten_job_dag_core::intake::parse_job_admission_request_value(&packed).map_err(denied)?;
    request.map_values(&mut super::convert::shell)
}

pub fn job_execution_request_value(input: super::ExecutionRequestValueInput<'_>) -> super::Result<super::IoValue> {
    shell_value(molten_job_dag_core::intake::job_execution_request_value(input))
}

pub fn parse_job_execution_request_value(value: &super::IoValue) -> super::Result<super::JobExecutionRequest> {
    let packed = super::convert::packed(value)?;
    let request = molten_job_dag_core::intake::parse_job_execution_request_value(&packed).map_err(denied)?;
    request.map_values(&mut super::convert::shell)
}

pub fn job_content_ref_value(content: &super::JobContentRef) -> super::Result<super::IoValue> {
    shell_value(molten_job_dag_core::intake::job_content_ref_value(content))
}

// r[impl molten.blob_ref_jobs.payload_model]
pub fn job_ref_submission_value(input: super::BlobRefJobSubmissionValueInput<'_>) -> super::Result<super::IoValue> {
    shell_value(molten_job_dag_core::intake::job_ref_submission_value(input))
}

const INLINE_TOKENS: [&str; 3] = ["inline-bytes", "inline-executable", "inline-dataset"];

/// The shell's text scan for inline payload tokens, which also sees annotations and printable
/// byte strings; the kernel parser then rescans every string, symbol, and label.
// r[impl molten.blob_ref_jobs.no_inline_large_bytes]
fn reject_inline_text_tokens(value: &super::IoValue) -> super::Result<()> {
    let text = crate::preserves_rail::to_text(value)?;
    match INLINE_TOKENS.iter().find(|token| text.contains(**token)) {
        Some(token) => Err(super::MoltenError::invalid_harness(format!(
            "job ref submission must use content refs, found inline token {token}"
        ))),
        None => Ok(()),
    }
}

pub fn parse_job_ref_submission_value(value: &super::IoValue) -> super::Result<super::BlobRefJobSubmission> {
    reject_inline_text_tokens(value)?;
    let packed = super::convert::packed(value)?;
    let submission = molten_job_dag_core::intake::parse_job_ref_submission_value(&packed).map_err(denied)?;
    submission.map_values(&mut super::convert::shell)
}
