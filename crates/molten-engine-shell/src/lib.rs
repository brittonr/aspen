//! The runtime facade (`engine`): the `no_std` dataspace kernel (`molten-dataspace-core`) plus
//! the `std` shells that stay here: the vat fixtures, the Syndicate reference harness, the
//! dataspace cache, envelope text rendering, routing traces and the Iroh, Wasmtime and Steel
//! adapters.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

#[path = "vat/mod.rs"]
mod actor_cell;
pub mod dataspace;
mod execution;
#[path = "boundary/error.rs"]
mod fault;
#[path = "admission/mod.rs"]
mod ingress;
#[path = "bridge/mod.rs"]
mod link;
#[path = "envelope/mod.rs"]
mod packet;
#[cfg(test)]
mod parity;
#[path = "config/mod.rs"]
mod settings;
mod values;

mod core_exports {
    pub use molten_dataspace_core::datum::RuntimeValue;
    pub use molten_dataspace_core::journal::*;
    pub use molten_dataspace_core::predicates::*;
    pub use molten_dataspace_core::spine::*;
}

mod shell_exports {
    pub use super::actor_cell::*;
    pub use super::dataspace::api::*;
    pub use super::execution::*;
    pub use super::fault::*;
    pub use super::ingress::*;
    pub use super::link::*;
    pub use super::packet::*;
    pub use super::settings::*;
    pub use super::values::*;
}

pub use core_exports::*;
pub use shell_exports::*;
