//! Value interop between `IOValue` callers and the kernel's `PackedValue` artifacts.

/// A retention artifact value a facade function accepts: the shell's `IOValue` or the kernel's
/// `PackedValue`, so callers holding either keep compiling unchanged.
pub trait ArtifactValue: core::fmt::Debug {
    /// The canonical packed value; annotations are dropped, as for canonical bytes.
    fn packed(&self) -> crate::failures::Result<molten_preserves_core::model::PackedValue>;

    /// The `IOValue` a text or `IOValue` consumer takes.
    fn io_value(&self) -> crate::failures::Result<preserves::IOValue>;
}

impl ArtifactValue for preserves::IOValue {
    fn packed(&self) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
        crate::codec::packed_from_iovalue(self)
    }

    fn io_value(&self) -> crate::failures::Result<preserves::IOValue> {
        Ok(self.clone())
    }
}

impl ArtifactValue for molten_preserves_core::model::PackedValue {
    fn packed(&self) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
        Ok(self.clone())
    }

    fn io_value(&self) -> crate::failures::Result<preserves::IOValue> {
        io(self)
    }
}

/// The `IOValue` of a kernel-built value.
pub(super) fn io(value: &molten_preserves_core::model::PackedValue) -> crate::failures::Result<preserves::IOValue> {
    crate::codec::iovalue_from_packed(value)
}

/// Converts a kernel builder result into the `IOValue` the facade returned before.
pub(super) fn io_result(
    value: molten_retention_core::failure::Result<molten_preserves_core::model::PackedValue>,
) -> crate::failures::Result<preserves::IOValue> {
    io(&value?)
}
