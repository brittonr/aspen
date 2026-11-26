//! `IOValue` faces of the kernel's job, admission, execution, and blob-ref receipts.

fn denied(error: molten_job_dag_core::denial::JobDagError) -> super::MoltenError {
    super::convert::denied(error)
}

/// A canonical `job-dag-receipt-v1` value.
pub(super) fn job_receipt_value(
    input: molten_job_dag_core::outcomes::JobReceiptInput<'_>,
) -> super::Result<super::IoValue> {
    super::convert::shell(molten_job_dag_core::outcomes::job_receipt_value(input).map_err(denied)?)
}

pub fn parse_job_receipt(value: &super::IoValue) -> super::Result<super::JobReceipt> {
    let packed = super::convert::packed(value)?;
    let receipt = molten_job_dag_core::outcomes::parse_job_receipt(&packed).map_err(denied)?;
    receipt.map_values(&mut super::convert::shell)
}

pub fn parse_job_admission_receipt_value(value: &super::IoValue) -> super::Result<super::JobAdmissionReceipt> {
    let packed = super::convert::packed(value)?;
    let receipt = molten_job_dag_core::outcomes::parse_job_admission_receipt_value(&packed).map_err(denied)?;
    receipt.map_values(&mut super::convert::shell)
}

pub fn parse_blob_ref_job_receipt_value(value: &super::IoValue) -> super::Result<super::JobReceipt> {
    let packed = super::convert::packed(value)?;
    let receipt = molten_job_dag_core::outcomes::parse_blob_ref_job_receipt_value(&packed).map_err(denied)?;
    receipt.map_values(&mut super::convert::shell)
}

/// The deny receipt for an execution request whose admission receipt is missing or unreadable.
pub fn missing_admission_execution_receipt_value(
    request_value: &super::IoValue,
    diagnostic: &str,
) -> super::Result<super::IoValue> {
    let request = super::parse_job_execution_request_value(request_value)?;
    super::convert::shell(molten_job_dag_core::outcomes::missing_admission_execution_receipt_value(
        &request, diagnostic,
    ))
}
