//! Context profile expansion, release profile validation, effective config readback, config
//! portability, pilot readiness, and development profiling boundary.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub(crate) mod bounded {
    pub(crate) use molten_preserves_core::bounded::VecSink;

    pub(crate) fn ensure_count_at_most(
        count: usize,
        maximum: usize,
        label: &str,
    ) -> molten_node_host::error::Result<()> {
        Ok(molten_preserves_core::bounded::ensure_count_at_most(count, maximum, label)?)
    }
}

pub mod config_portability_core;
pub mod context_profile_core;
pub mod effective_config_core;
pub mod pilot_readiness;
pub mod profiling;
pub mod release_profile_core;
