//! Pure `#![no_std]` planning, admission, denial-receipt, and replayable transcript validation
//! kernel for the Wasmtime 49 typed WIT RPC profile (`molten-fabric-wit-rpc-v1`).
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

mod bounds;
pub mod model;
pub mod planning;
pub mod transcript;
mod vocab;

pub use self::bounds::*;
pub use self::vocab::*;
