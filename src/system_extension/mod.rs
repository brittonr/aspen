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

mod component_exports {
    pub use super::component::Binding;
    pub use super::component::ComponentCallbackHostFactory;
    pub use super::component::Executor;
    pub use super::component::HostedObservation;
    pub use super::component::Installation;
    pub use super::component::PublicationObservation;
}

pub use canonical::*;
pub use executionfabric::*;
pub use fixture::*;
pub use host::*;
pub use molten_core::system_extension::*;
pub use native_host::*;

pub use self::component_exports::*;
