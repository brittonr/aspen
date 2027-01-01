//! Conversions between the shell's `IOValue` records and the kernel's packed records, and from
//! kernel refusals to the shell's `Failure`.

type PackedValue = molten_preserves_core::model::PackedValue;
type JobDagError = molten_job_dag_core::denial::WorkflowError;

/// The packed value of a shell value; annotations are dropped, as canonical bytes drop them.
pub(in super::super) fn packed(value: &super::super::IoValue) -> super::super::Result<PackedValue> {
    crate::codec::packed_from_iovalue(value)
}

/// The shell value of a kernel packed value.
pub(in super::super) fn shell(value: PackedValue) -> super::super::Result<super::super::IoValue> {
    crate::codec::iovalue_from_packed(&value)
}

/// The shell failure of a kernel refusal, with the same class and message.
pub(in super::super) fn denied(error: JobDagError) -> super::super::MoltenError {
    super::super::MoltenError::from_kernel(error)
}

/// The kernel refusal of a shell failure raised inside a kernel port: an invalid-harness failure
/// keeps its message; any other failure keeps its rendered text.
pub(in super::super) fn refusal(error: super::super::MoltenError) -> JobDagError {
    match error {
        super::super::MoltenError::InvalidHarness(message) => JobDagError::rejected(message),
        other => JobDagError::rejected(other.to_string()),
    }
}
