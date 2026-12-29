//! Canonical transport artifacts plus live Iroh and deterministic adapter shells.
//!
//! Pure protocol-registration, session, stream, framing, flow-control,
//! cancellation, and failure laws are owned by `molten-core`.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::module_file_count,
        reason = "transport separates cross-process mechanisms, ports, shells, projection, mechanisms, and tests"
    )
)]

mod adapters;
mod address;
mod canonical;
mod consumer;
pub mod cross_process;
pub mod mesh_shell;
mod ports;
pub mod revocation_lane;
mod shell;
pub mod unix_peercred;

#[cfg(test)]
mod tests;

pub use adapters::*;
pub use address::*;
pub use canonical::*;
pub use consumer::*;
pub use cross_process::exports::*;
pub use molten_core::fabric_transport::*;
pub use ports::*;
pub use shell::*;
