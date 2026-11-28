//! Kernel unit tests and bounded properties.

mod delegation;
mod offload;
mod outcomes;
mod parity;
mod scan;
mod shapes;

/// The kernel's own canonical-byte-order walk as the value-order port. The shell binds its
/// `IOValue` walk; kernel tests that pin a refusal name a token no set or dictionary reorders.
pub(crate) struct CanonicalOrder;

impl crate::graph::AmbientTokenOrder for CanonicalOrder {
    fn first_ambient_token(
        &self,
        value: &molten_preserves_core::model::PackedValue,
    ) -> crate::denial::Result<Option<String>> {
        crate::codec::canonical_ambient_token(value)
    }
}
