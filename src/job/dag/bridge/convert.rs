//! Conversions between the shell's `IOValue` records and the kernel's packed records, and from
//! kernel refusals to the shell's `Failure`.

type PackedValue = molten_preserves_core::model::PackedValue;
type JobDagError = molten_job_dag_core::denial::JobDagError;

/// The packed value of a shell value; annotations are dropped, as canonical bytes drop them.
pub(super) fn packed(value: &super::IoValue) -> super::Result<PackedValue> {
    crate::preserves_rail::packed_from_iovalue(value)
}

/// The shell value of a kernel packed value.
pub(super) fn shell(value: PackedValue) -> super::Result<super::IoValue> {
    crate::preserves_rail::iovalue_from_packed(&value)
}

/// The shell failure of a kernel refusal, with the same class and message.
pub(super) fn denied(error: JobDagError) -> super::MoltenError {
    super::MoltenError::from_kernel(error)
}

/// The kernel refusal of a shell failure raised inside a kernel port: an invalid-harness failure
/// keeps its message; any other failure keeps its rendered text.
pub(super) fn refusal(error: super::MoltenError) -> JobDagError {
    match error {
        super::MoltenError::InvalidHarness(message) => JobDagError::rejected(message),
        other => JobDagError::rejected(other.to_string()),
    }
}
