//! Non-default NASA SpaceWasm interpreter pilot; never a Wasmtime fallback.
//! Exact external materialization/static/differential evidence is mandatory.

#![feature(register_tool)]
#![register_tool(octet)]
#[forbid(unsafe_code)]
pub mod admission;
// Exports NASA SpaceWasm's `extern "C"` `__spacewasm_{alloc,dealloc,memory_statistics}` allocator
// symbols and implements `spacewasm::WasmMemoryAllocator`.
pub(crate) mod allocation;
#[forbid(unsafe_code)]
mod audit;
#[forbid(unsafe_code)]
#[path = "support/authority.rs"]
pub mod authority;
// Implements NASA SpaceWasm's raw-pointer `WasmStream` chunk loan contract.
mod chunkloan;
#[forbid(unsafe_code)]
#[path = "support/continuation.rs"]
pub mod continuation;
#[forbid(unsafe_code)]
pub(crate) mod engine {
    pub(crate) use crate::runner::*;
}
#[forbid(unsafe_code)]
pub mod evidence;
#[forbid(unsafe_code)]
pub(crate) mod fixture;
#[forbid(unsafe_code)]
#[path = "fixture/authority.rs"]
mod fixtureauthority;
#[forbid(unsafe_code)]
#[path = "fixture/effects.rs"]
mod fixtureeffects;
#[forbid(unsafe_code)]
#[path = "support/fsguard.rs"]
mod fsguard;
#[forbid(unsafe_code)]
pub mod guest_sdk {
    pub use crate::sdk::*;
}
#[forbid(unsafe_code)]
#[path = "support/host.rs"]
pub mod host;
#[forbid(unsafe_code)]
pub(crate) mod inspection {
    pub(crate) use crate::audit::*;
}
#[forbid(unsafe_code)]
mod migration;
#[forbid(unsafe_code)]
pub mod operator;
#[forbid(unsafe_code)]
#[path = "support/playback.rs"]
mod playback;
#[forbid(unsafe_code)]
#[path = "support/preset.rs"]
mod preset;
// Sends `SIGKILL` to the isolated verifier process group via `extern "C" { fn kill(...) }` on drop.
mod process;
#[forbid(unsafe_code)]
pub mod pilot {
    pub mod allocation {
        pub use crate::allocation::*;
    }
    pub mod engine {
        pub use crate::runner::*;
    }
    pub mod fixture {
        pub use crate::fixture::*;
    }
    pub mod inspection {
        pub use crate::audit::*;
    }
    pub mod receipt {
        pub use crate::receipt::*;
    }
    pub mod replay {
        pub use crate::playback::*;
    }
    pub mod store_path {
        pub use crate::fsguard::*;
    }
    pub mod stream {
        pub use crate::chunkloan::*;
    }
}
#[forbid(unsafe_code)]
pub mod profile {
    pub use crate::preset::*;
}
#[forbid(unsafe_code)]
pub(crate) mod receipt;
#[forbid(unsafe_code)]
pub(crate) mod replay {
    pub(crate) use crate::playback::*;
}
#[forbid(unsafe_code)]
mod runner;
#[forbid(unsafe_code)]
mod runtime;
#[forbid(unsafe_code)]
mod sdk;
#[forbid(unsafe_code)]
pub mod shadow_rebase {
    pub use crate::migration::*;
}
#[forbid(unsafe_code)]
pub mod status;
#[forbid(unsafe_code)]
pub(crate) mod store_path {
    pub(crate) use crate::fsguard::*;
}
#[forbid(unsafe_code)]
pub(crate) mod stream {
    pub(crate) use crate::chunkloan::*;
}
#[forbid(unsafe_code)]
mod vm;
#[forbid(unsafe_code)]
pub mod wasmtime_host {
    pub use crate::runtime::*;
}

/// Losslessly widen `usize` to `u64`, statically enforced at compile time (`usize::BITS <= 64`).
pub(crate) const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
