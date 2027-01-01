//! `IOValue` faces of the kernel's job, admission, execution, and blob-ref receipts.

fn denied(error: molten_job_dag_core::denial::WorkflowError) -> super::super::MoltenError {
    super::super::bridge::convert::denied(error)
}

/// A canonical `job-dag-receipt-v1` value.
pub(in super::super) fn job_receipt_value(
    input: molten_job_dag_core::outcomes::WorkflowReceiptInput<'_>,
) -> super::super::Result<super::super::IoValue> {
    super::super::bridge::convert::shell(molten_job_dag_core::outcomes::workflow_receipt_value(input).map_err(denied)?)
}

pub fn parse_job_receipt(value: &super::super::IoValue) -> super::super::Result<super::super::JobReceipt> {
    let packed = super::super::bridge::convert::packed(value)?;
    let receipt = molten_job_dag_core::outcomes::parse_workflow_receipt(&packed).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_job_admission_receipt_value(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::JobAdmissionReceipt> {
    let packed = super::super::bridge::convert::packed(value)?;
    let receipt = molten_job_dag_core::outcomes::parse_admission_receipt_value(&packed).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_blob_ref_job_receipt_value(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::JobReceipt> {
    let packed = super::super::bridge::convert::packed(value)?;
    let receipt = molten_job_dag_core::outcomes::parse_blob_ref_receipt_value(&packed).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}

/// The deny receipt for an execution request whose admission receipt is missing or unreadable.
pub fn missing_admission_execution_receipt_value(
    request_value: &super::super::IoValue,
    diagnostic: &str,
) -> super::super::Result<super::super::IoValue> {
    let request = super::super::parse_job_execution_request_value(request_value)?;
    super::super::bridge::convert::shell(molten_job_dag_core::outcomes::missing_admission_execution_receipt_value(
        &request, diagnostic,
    ))
}
