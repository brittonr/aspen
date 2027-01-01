//! Capability-rooted node host boundary for Molten.
//!
//! This crate owns local node-state and typed local-store authority. It does
//! not own CLI parsing, operator presentation, release policy, workload
//! semantics, or test harness orchestration.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]
#![cfg_attr(unix, feature(peer_credentials_unix_socket))]

pub mod compute_agent {
    pub use crate::scheduler::*;
}
mod daemon;
pub mod error;
#[path = "zero_trust/mod.rs"]
mod guard;
pub mod local_personal {
    pub use crate::standalone::*;
}
pub mod local_store;
#[path = "node/state/mod.rs"]
pub mod node_state;
pub mod observability;
mod scheduler;
pub mod serve_loop {
    pub use crate::daemon::*;
}
mod standalone;
pub mod zero_trust {
    pub mod break_glass_host {
        pub use crate::guard::rescue::*;
    }
    pub mod continuity_gc_holds {
        pub use crate::guard::pins::*;
    }
    pub mod ebpf_containment_host {
        pub use crate::guard::sandbox::*;
    }
    pub mod rollout_controller {
        pub use crate::guard::phases::*;
    }
    pub mod unix_peercred {
        pub use crate::guard::ipc::*;
    }
    pub use crate::guard::*;
}

pub mod continuity_dataspace {
    pub use molten_dataspace_core::continuity::*;
}

pub mod continuity_holds {
    pub use molten_preserves_core::identity::ContentRef;
    pub use molten_retention_core::continuity_holds::*;
}

pub mod core_api {
    pub use molten_core::*;
}

pub mod host_clock {
    /// Capability-backed monotonic instant type re-exported from `cap_std::time`.
    pub type MonotonicInstant = cap_std::time::Instant;

    /// Capability-backed host monotonic and wall clocks wrapping `cap_std::time`.
    pub struct TimeSource {
        monotonic: cap_std::time::MonotonicClock,
        system: cap_std::time::SystemClock,
    }

    impl std::fmt::Debug for TimeSource {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.debug_struct("TimeSource").finish_non_exhaustive()
        }
    }

    impl TimeSource {
        /// Open the host's ambient monotonic and system wall clocks once at a shell boundary.
        #[must_use]
        pub fn open_ambient() -> Self {
            Self {
                monotonic: cap_std::time::MonotonicClock::new(cap_std::ambient_authority()),
                system: cap_std::time::SystemClock::new(cap_std::ambient_authority()),
            }
        }

        /// Sample the monotonic clock capability as a capability-backed [`MonotonicInstant`].
        #[must_use]
        pub fn now_monotonic(&self) -> MonotonicInstant {
            self.monotonic.now()
        }

        /// Measure elapsed monotonic time since `origin` through this clock capability.
        #[must_use]
        pub fn elapsed_since(&self, origin: MonotonicInstant) -> std::time::Duration {
            self.monotonic.elapsed(origin)
        }

        /// Sample the wall clock capability as a standard `SystemTime`.
        #[must_use]
        pub fn now_wall(&self) -> std::time::SystemTime {
            self.system.now().into_std()
        }
    }
}

pub mod prelude {
    pub use crate::compute_agent::*;
    pub use crate::error::Failure;
    pub use crate::error::Result;
    pub use crate::local_personal::*;
    pub use crate::local_store::*;
    pub use crate::node_state::*;
    pub use crate::observability::*;
    pub use crate::serve_loop::*;
}
