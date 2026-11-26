//! Node profile config resolution, decided by `molten_service_fsm_core::node_profile_config`, with
//! the node config and resolution receipt handed to shell callers as `IOValue`s.

pub use molten_service_fsm_core::node_profile_config::BackedInput;
pub use molten_service_fsm_core::node_profile_config::Checked;
pub use molten_service_fsm_core::node_profile_config::LocalDefaultInput;
pub use molten_service_fsm_core::node_profile_config::Overrides;

/// A resolution whose node config and receipt are `IOValue`s.
pub type Resolved = molten_service_fsm_core::node_profile_config::Resolved<preserves::IOValue>;

pub fn resolve_backed(input: &BackedInput) -> crate::error::Result<Resolved> {
    shell_resolution(molten_service_fsm_core::node_profile_config::resolve_backed(input))
}

pub fn resolve_local_default(input: &LocalDefaultInput) -> crate::error::Result<Resolved> {
    shell_resolution(molten_service_fsm_core::node_profile_config::resolve_local_default(input))
}

fn shell_resolution(
    resolved: molten_service_fsm_core::error::Result<molten_service_fsm_core::node_profile_config::Resolved>,
) -> crate::error::Result<Resolved> {
    resolved
        .map_err(crate::error::Failure::from_kernel)?
        .try_map_values(|value| crate::preserves_rail::iovalue_from_packed(&value))
}

#[cfg(test)]
#[path = "config/tests.rs"]
mod tests;
