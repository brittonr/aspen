#![feature(register_tool)]
#![register_tool(octet)]
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

//! Pure Wasm component admission, runtime-profile validation, and optimization policy.
//!
//! The crate evaluates parsed component facts, typed import grants, and reviewed profile exports
//! into deterministic allow/deny decisions and computes canonical packed Preserves BLAKE3 profile
//! identities via `molten-preserves-core`. It links no Wasmtime, `wasmparser`, filesystem,
//! `serde_json`, or `std` Preserves code: the `molten` shell (`src/wasm/`) embeds the generated
//! profile exports from `config/`, decodes them, inspects component bytes, and supplies the
//! declared import-surface verdict through an explicit port.
// r[impl molten.wasm.no_std_wasm_policy_kernel]
// r[impl molten.project.tier1_no_std_kernel_crates]

extern crate alloc;

mod canary;
mod sdk;

pub mod component;
pub mod fabric;
pub mod guest_sdk {
    pub use crate::sdk::*;
}
pub mod performance;
pub mod refs;
pub mod shadow_upgrade {
    pub use crate::canary::*;
}
pub mod witrpc;

#[cfg(test)]
mod tests;
