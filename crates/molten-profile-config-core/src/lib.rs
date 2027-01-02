//! Context profile expansion, release profile validation, effective config readback, config
//! portability, pilot readiness, and development profiling boundary.

#![forbid(unsafe_code)]

pub(crate) mod bounded {
    pub(crate) fn ensure_within<const MAX: usize>(count: usize, label: &str) -> molten_node_host::error::Result<()> {
        Ok(molten_preserves_core::bounded::ensure_count_at_most(count, MAX, label)?)
    }

    pub(crate) fn string_values<const MAX: usize>(
        values: &[String],
        label: &str,
    ) -> molten_node_host::error::Result<Vec<preserves::IOValue>> {
        ensure_within::<MAX>(values.len(), label)?;
        Ok(values.iter().map(|value| molten_preserves_shell::string(value)).collect())
    }

    pub(crate) fn validate_ref(
        reference: &str,
        label: molten_preserves_shell::FieldLabel<'_>,
    ) -> molten_node_host::error::Result<()> {
        molten_preserves_shell::validate_content_ref(reference).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("invalid {} ref {reference}: {error}", label.0))
        })
    }

    pub(crate) fn validate_text(
        label: molten_preserves_shell::FieldLabel<'_>,
        value: &str,
    ) -> molten_node_host::error::Result<()> {
        if value.trim().is_empty() {
            Err(molten_node_host::error::Failure::invalid_harness(format!("{} must not be empty", label.0)))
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
