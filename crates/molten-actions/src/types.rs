mod adapters;
mod domain;
mod inputs;
mod profiles;
mod receipts;
mod records;

pub use self::adapters::*;
pub use self::domain::*;
pub use self::inputs::*;
pub use self::profiles::*;
pub use self::receipts::*;
pub use self::records::*;

pub(super) type IoValue = preserves::IOValue;
pub(super) type PackedValue = molten_preserves_core::model::PackedValue;
pub(super) type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

pub(super) fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(authority_kernel_failure)
}

pub(super) fn packed(value: &IoValue) -> Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

pub(super) fn shell_value(value: &PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

/// Builds a record in the kernel and hands it to `IOValue` callers.
pub(super) fn build(record: molten_capability_authority_core::denial::Result<PackedValue>) -> Result<IoValue> {
    shell_value(&kernel(record)?)
}

/// Parses `value` in the kernel; the parsed record keeps the caller's `IOValue`.
pub(super) fn parse<T>(
    value: &IoValue,
    parser: impl FnOnce(&PackedValue) -> molten_capability_authority_core::denial::Result<T>,
) -> Result<T> {
    kernel(parser(&packed(value)?))
}
