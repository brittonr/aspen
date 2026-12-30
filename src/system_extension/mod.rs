//! Canonical system-extension artifacts and the executable callback host.
//!
//! Pure admission, lifecycle, dispatch, resource, and supervision laws are
//! re-exported from `molten-core`. This module adds canonical Preserves/BLAKE3
//! identity and a thin imperative executor shell. It is intentionally separate
//! from the ordinary receipt-first plugin host.

pub(crate) mod canonical;
pub mod component;
mod executionfabric;
mod fixture;
mod host;
mod native_host;

#[cfg(test)]
pub(crate) mod tests;

pub use canonical::*;
pub use component::Binding;
pub use component::ComponentCallbackHostFactory;
pub use component::Executor;
pub use component::HostedObservation;
pub use component::Installation;
pub use component::PublicationObservation;
pub use executionfabric::*;
pub use fixture::*;
pub use host::*;
pub use molten_core::system_extension::*;
pub use native_host::*;
