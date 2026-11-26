//! Value interop between `IOValue` callers and the kernel's `PackedValue` artifacts.

/// A retention artifact value a facade function accepts: the shell's `IOValue` or the kernel's
/// `PackedValue`, so callers holding either keep compiling unchanged.
pub trait ArtifactValue: core::fmt::Debug {
    /// The canonical packed value; annotations are dropped, as for canonical bytes.
    fn packed(&self) -> crate::error::Result<molten_preserves_core::model::PackedValue>;

    /// The `IOValue` a text or `IOValue` consumer takes.
    fn io_value(&self) -> crate::error::Result<preserves::IOValue>;
}

impl ArtifactValue for preserves::IOValue {
    fn packed(&self) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
        crate::preserves_rail::packed_from_iovalue(self)
    }

    fn io_value(&self) -> crate::error::Result<preserves::IOValue> {
        Ok(self.clone())
    }
}

impl ArtifactValue for molten_preserves_core::model::PackedValue {
    fn packed(&self) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
        Ok(self.clone())
    }

    fn io_value(&self) -> crate::error::Result<preserves::IOValue> {
        io(self)
    }
}

/// The `IOValue` of a kernel-built value.
pub(super) fn io(value: &molten_preserves_core::model::PackedValue) -> crate::error::Result<preserves::IOValue> {
    crate::preserves_rail::iovalue_from_packed(value)
}

/// Converts a kernel builder result into the `IOValue` the facade returned before.
pub(super) fn io_result(
    value: molten_retention_core::failure::Result<molten_preserves_core::model::PackedValue>,
) -> crate::error::Result<preserves::IOValue> {
    io(&value?)
}

/// The kernel read port under the facade's name: every [`molten_retention_core::port::Store`] is
/// a `RetentionStore`, so bounds written against either name accept the same stores.
pub trait RetentionStore: molten_retention_core::port::Store {}

impl<T> RetentionStore for T where T: molten_retention_core::port::Store + ?Sized {}
