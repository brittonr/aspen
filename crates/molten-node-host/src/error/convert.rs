//! Conversions from the typed errors of the `no_std` kernels back into [`super::Failure`].
//!
//! A kernel error names its shell class through [`molten_preserves_core::fault::Classified`] and
//! renders the shell message through `Display`; the conversion keeps both, so `Failure::class()`,
//! `Display` and equality are the same as before the code moved into a kernel. See
//! `molten_preserves_core::fault` for the convention.

use molten_preserves_core::fault::Classified;

impl super::Failure {
    /// The failure a classified kernel error maps back to: `InvalidHarness` or `Preserves`, with
    /// the kernel error's message.
    pub fn from_kernel<E: Classified>(error: E) -> Self {
        let message = error.to_string();
        match error.failure_kind() {
            molten_preserves_core::fault::FailureKind::InvalidHarness => Self::InvalidHarness(message),
            molten_preserves_core::fault::FailureKind::Preserves => Self::Preserves(message),
        }
    }
}

impl From<molten_preserves_core::view::ViewError> for super::Failure {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::from_kernel(error)
    }
}

impl From<molten_preserves_core::bounded::BoundError> for super::Failure {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::from_kernel(error)
    }
}

impl From<molten_dataspace_core::denial::DataspaceError> for super::Failure {
    fn from(error: molten_dataspace_core::denial::DataspaceError) -> Self {
        Self::from_kernel(error)
    }
}

/// Lets unchanged retention callers keep `?` on re-exported `molten_retention_core` functions.
impl From<molten_retention_core::failure::KernelError> for super::Failure {
    fn from(error: molten_retention_core::failure::KernelError) -> Self {
        Self::from_kernel(error)
    }
}

/// A retention kernel step over the shell store: a kernel denial keeps its class and message, and
/// a store failure stays the shell failure it already was.
impl From<molten_retention_core::failure::PortError<super::Failure>> for super::Failure {
    fn from(error: molten_retention_core::failure::PortError<super::Failure>) -> Self {
        match error {
            molten_retention_core::failure::PortError::Kernel(denial) => Self::from_kernel(denial),
            molten_retention_core::failure::PortError::Store(failure) => failure,
        }
    }
}

/// Lets unchanged catalog, upgrade, plugin, secret, and peer callers keep `?` on re-exported
/// `molten_catalog_upgrades_core` functions.
impl From<molten_catalog_upgrades_core::failure::KernelError> for super::Failure {
    fn from(error: molten_catalog_upgrades_core::failure::KernelError) -> Self {
        Self::from_kernel(error)
    }
}

#[cfg(test)]
mod tests {
    type Failure = super::super::Failure;

    /// A codec denial, to cover the `Preserves` class.
    #[derive(Debug)]
    struct CodecDenial;

    impl core::fmt::Display for CodecDenial {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("malformed packed Preserves input: truncated")
        }
    }

    impl core::error::Error for CodecDenial {}

    impl molten_preserves_core::fault::Classified for CodecDenial {
        fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
            molten_preserves_core::fault::FailureKind::Preserves
        }
    }

    #[test]
    fn view_denials_become_invalid_harness_failures_with_the_same_message() {
        let error = molten_preserves_core::view::ViewError::ExpectedString { field: "name".into() };
        assert_eq!(Failure::from(error), Failure::InvalidHarness("expected string for name".into()));
    }

    #[test]
    fn bound_denials_become_invalid_harness_failures_with_the_same_message() {
        let error = molten_preserves_core::bounded::BoundError::CountExceeded {
            label: "pins".into(),
            count: 3,
            maximum: 2,
        };
        let failure = Failure::from(error);
        assert_eq!(failure, Failure::invalid_harness("pins count 3 exceeds maximum 2"));
        assert_eq!(failure.to_string(), "invalid harness artifact: pins count 3 exceeds maximum 2");
        assert_eq!(failure.class(), None);
    }

    #[test]
    fn codec_class_denials_stay_codec_failures() {
        let failure = Failure::from_kernel(CodecDenial);
        assert_eq!(failure, Failure::Preserves("malformed packed Preserves input: truncated".into()));
        assert_ne!(failure, Failure::invalid_harness(CodecDenial.to_string()));
    }

    #[test]
    fn retention_kernel_denials_keep_their_message_and_class() {
        let denial = molten_retention_core::failure::KernelError::invalid_harness("unsupported retention class x");
        assert_eq!(Failure::from(denial.clone()), Failure::invalid_harness("unsupported retention class x"));
        let port: molten_retention_core::failure::PortError<Failure> = denial.into();
        assert_eq!(Failure::from(port), Failure::invalid_harness("unsupported retention class x"));
        let store = molten_retention_core::failure::PortError::Store(Failure::Io("missing pin".into()));
        assert_eq!(Failure::from(store), Failure::Io("missing pin".into()));
    }

    #[test]
    fn catalog_kernel_denials_keep_their_message_and_class() {
        let denial = molten_catalog_upgrades_core::failure::KernelError::invalid_harness("unknown plugin x");
        assert_eq!(Failure::from(denial), Failure::invalid_harness("unknown plugin x"));
        let codec = molten_catalog_upgrades_core::failure::KernelError::preserves("truncated value");
        assert_eq!(Failure::from(codec), Failure::Preserves("truncated value".into()));
    }
}
