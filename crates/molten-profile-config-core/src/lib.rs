//! Context profile expansion, release profile validation, effective config readback, config
//! portability, pilot readiness, and development profiling boundary.

#![forbid(unsafe_code)]

pub(crate) mod bounded {
    pub(crate) fn ensure_count_at_most(
        count: usize,
        maximum: usize,
        label: &str,
    ) -> molten_node_host::error::Result<()> {
        Ok(molten_preserves_core::bounded::ensure_count_at_most(count, maximum, label)?)
    }

    pub(crate) fn validate_ref(reference: &str, label: &str) -> molten_node_host::error::Result<()> {
        molten_preserves_shell::validate_content_ref(reference).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("invalid {label} ref {reference}: {error}"))
        })
    }

    pub(crate) fn validate_text(label: &str, value: &str) -> molten_node_host::error::Result<()> {
        if value.trim().is_empty() {
            Err(molten_node_host::error::Failure::invalid_harness(format!("{label} must not be empty")))
        } else {
            Ok(())
        }
    }
}

pub mod config_portability_core;
pub mod context_profile_core;
pub mod effective_config_core;
#[path = "readiness.rs"]
pub mod pilot_readiness;
pub mod profiling;
pub mod release_profile_core;
