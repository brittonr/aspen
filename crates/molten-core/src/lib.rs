#![feature(register_tool)]
#![register_tool(octet)]
// r[impl molten.project.molten_core_no_std]
// Library builds without the `std` feature are `#![no_std]` + `alloc`; the unit-test harness keeps
// the standard library so test-only helpers stay unchanged across both feature profiles.
#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items that the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles and the
// standalone Octet consumers that mount these modules keep compiling against `std`.

//! Pure Molten boundary cores.
//!
//! This crate intentionally has no filesystem, process, network, clock, Redb,
//! Wasmtime, Steel, Nickel runtime, Iroh, or CLI dependencies. It owns small
//! in-memory decision cores that adapter shells can call before side effects.
//!
//! Without the default `std` feature the crate is `#![no_std]` and uses only `core`, `alloc`,
//! and `#![no_std]` dependencies including `kamacite-core` (`fleet_domain_types`). The `std`
//! feature enables `kamacite-core/std` for `live_binding` and `world_merge`, and adds
//! `world_branch_authority` (which depends on `basalt`, still requiring `std`).

extern crate alloc;

#[cfg(not(any(feature = "std", test)))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
pub(crate) mod no_std_prelude {
    pub(crate) use alloc::borrow::ToOwned;
    pub(crate) use alloc::boxed::Box;
    pub(crate) use alloc::format;
    pub(crate) use alloc::string::String;
    pub(crate) use alloc::string::ToString;
    pub(crate) use alloc::vec;
    pub(crate) use alloc::vec::Vec;
    pub(crate) use core::prelude::rust_2024::*;
}

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub mod nominal;
pub mod prelude;
#[cfg(feature = "std")]
pub mod world_merge;
pub mod world_promotion;

#[path = "accumulate.rs"]
mod accum;
#[path = "addressable_actor/mod.rs"]
mod actor;
#[path = "fabric_time/mod.rs"]
mod chronos;
#[path = "content_store_adapter/mod.rs"]
mod csa;
#[path = "dag_sync/mod.rs"]
mod dagsync;
#[path = "coordination_delivery/mod.rs"]
mod delivery;
#[cfg(feature = "executable-extents")]
#[path = "executable_extent/mod.rs"]
mod exbin;
#[path = "fabric_execution/mod.rs"]
mod exec;
#[path = "federation/mod.rs"]
mod fed;
#[path = "cluster_harness/mod.rs"]
mod harness;
#[path = "compute_capacity/mod.rs"]
mod headroom;
#[path = "node_ingress/mod.rs"]
mod ingress;
#[path = "fabric_crypto_identity/mod.rs"]
mod keystore;
#[path = "fleet_domain_types/mod.rs"]
mod ktypes;
#[cfg(feature = "std")]
#[path = "live_binding/mod.rs"]
mod livepin;
#[path = "fabric/mod.rs"]
mod loom;
#[path = "outside_in/mod.rs"]
mod outin;
#[path = "fabric_durability/mod.rs"]
mod persist;
#[path = "planning.rs"]
mod plan;
#[path = "prolly_map/mod.rs"]
mod prolly;
#[path = "consensus_recovery/mod.rs"]
mod quorumfix;
#[path = "content_replication/mod.rs"]
mod repl;
#[path = "fabric_membership/mod.rs"]
mod roster;
#[path = "fabric_simulation/mod.rs"]
mod sim;
#[path = "protocol_oracle/mod.rs"]
mod specchk;
#[path = "committed_stream/mod.rs"]
mod streamlog;
#[path = "collaboration_scope/mod.rs"]
mod team;
#[path = "marble_store/mod.rs"]
mod vaultdir;
#[path = "fabric_observability/mod.rs"]
mod watchtower;
#[path = "codec.rs"]
mod wirefmt;
#[path = "fabric_transport/mod.rs"]
mod xport;
// `release_dependency` republishes the internal `provenance` module.
#[path = "startup_binding/mod.rs"]
mod bootpin;
mod nixpath;
#[path = "world_witness/mod.rs"]
mod notary;
mod provenance;
mod shared;
#[path = "system_extension/mod.rs"]
mod sysext;
#[path = "stack/mod.rs"]
mod tier;
#[path = "world_benchmark/mod.rs"]
mod wbench;
#[cfg(feature = "std")]
#[path = "world_branch_authority/mod.rs"]
mod wbranch;
#[path = "worldcommit/mod.rs"]
mod wcommit;
#[path = "world_distribution/mod.rs"]
mod wdist;
#[path = "world_faults/mod.rs"]
mod wfaults;
#[path = "world_head/mod.rs"]
mod whead;
#[path = "world_operator/mod.rs"]
mod woper;
#[path = "world_state_oracle/mod.rs"]
mod woracle;
#[path = "world_replay/mod.rs"]
mod wreplay;
#[path = "world_snapshot/mod.rs"]
mod wsnap;

macro_rules! export_group {
    ($group:ident { $( $(#[$meta:meta])* $public:ident => $internal:ident ),+ $(,)? }) => {
        mod $group {
            $(
                $(#[$meta])*
                pub mod $public {
                    pub use crate::$internal::*;
                }
            )+
        }
        pub use $group::*;
    };
}

export_group!(kernel {
    accumulate => accum,
    addressable_actor => actor,
    cluster_harness => harness,
    collaboration_scope => team,
    committed_stream => streamlog,
    compute_capacity => headroom,
    consensus_recovery => quorumfix,
    coordination_delivery => delivery,
    node_ingress => ingress,
});

export_group!(graph {
    codec => wirefmt,
    content_replication => repl,
    content_store_adapter => csa,
    dag_sync => dagsync,
    #[cfg(feature = "executable-extents")]
    executable_extent => exbin,
    federation => fed,
    prolly_map => prolly,
});

mod mesh {
    pub mod fabric {
        pub(crate) use crate::loom::internal::*;
        pub use crate::loom::*;
    }
    pub mod fabric_crypto_identity {
        pub use crate::keystore::*;
    }
    pub mod fabric_durability {
        pub use crate::persist::*;
    }
    pub mod fabric_execution {
        pub use crate::exec::*;
    }
    pub mod fabric_membership {
        pub use crate::roster::*;
    }
    pub mod fabric_observability {
        pub use crate::watchtower::*;
    }
    pub mod fabric_simulation {
        pub use crate::sim::*;
    }
    pub mod fabric_time {
        pub use crate::chronos::*;
    }
}
pub use mesh::*;

export_group!(rail {
    fabric_transport => xport,
    fleet_domain_types => ktypes,
    #[cfg(feature = "std")]
    live_binding => livepin,
    marble_store => vaultdir,
    outside_in => outin,
    planning => plan,
    protocol_oracle => specchk,
    release_dependency => provenance,
    stack => tier,
    startup_binding => bootpin,
    store_path => nixpath,
    system_extension => sysext,
});

export_group!(realm {
    world_benchmark => wbench,
    #[cfg(feature = "std")]
    world_branch_authority => wbranch,
    world_commit => wcommit,
    world_distribution => wdist,
    world_faults => wfaults,
    world_head => whead,
    world_operator => woper,
    world_replay => wreplay,
    world_snapshot => wsnap,
    world_state_oracle => woracle,
    world_witness => notary,
});
