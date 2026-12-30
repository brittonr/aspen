//! Non-default NASA SpaceWasm interpreter pilot; never a Wasmtime fallback.
//! Exact external materialization/static/differential evidence is mandatory.

#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[forbid(unsafe_code)]
pub mod admission;
// Exports NASA SpaceWasm's `extern "C"` `__spacewasm_{alloc,dealloc,memory_statistics}` allocator
// symbols and implements `spacewasm::WasmMemoryAllocator`.
pub mod allocation;
#[forbid(unsafe_code)]
pub mod authority;
#[forbid(unsafe_code)]
pub mod continuation;
#[forbid(unsafe_code)]
pub mod engine;
#[forbid(unsafe_code)]
pub mod evidence;
#[forbid(unsafe_code)]
pub mod fixture;
#[forbid(unsafe_code)]
mod fixtureauthority;
#[forbid(unsafe_code)]
mod fixtureeffects;
#[forbid(unsafe_code)]
pub mod guest_sdk;
#[forbid(unsafe_code)]
pub mod host;
#[forbid(unsafe_code)]
pub mod inspection;
#[forbid(unsafe_code)]
mod machine;
#[forbid(unsafe_code)]
pub mod operator;
// Sends `SIGKILL` to the isolated verifier process group via `extern "C" { fn kill(...) }` on drop.
mod process;
#[forbid(unsafe_code)]
pub mod profile;
#[forbid(unsafe_code)]
pub mod receipt;
#[forbid(unsafe_code)]
pub mod replay;
#[forbid(unsafe_code)]
pub mod shadow_rebase;
#[forbid(unsafe_code)]
pub mod status;
#[forbid(unsafe_code)]
pub mod store_path;
// Implements NASA SpaceWasm's raw-pointer `WasmStream` chunk loan contract.
pub mod stream;
#[forbid(unsafe_code)]
pub mod wasmtime_host;

/// Losslessly widen `usize` to `u64`, statically enforced at compile time (`usize::BITS <= 64`).
pub(crate) const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
