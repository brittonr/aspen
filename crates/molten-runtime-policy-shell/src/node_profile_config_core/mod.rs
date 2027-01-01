//! Node profile config resolution, decided by `molten_service_fsm_core::profile`, with
//! the node config and resolution receipt handed to shell callers as `IOValue`s.

pub use molten_service_fsm_core::profile::BackedInput;
pub use molten_service_fsm_core::profile::Checked;
pub use molten_service_fsm_core::profile::LocalDefaultInput;
pub use molten_service_fsm_core::profile::Overrides;

/// A resolution whose node config and receipt are `IOValue`s.
pub type Resolved = molten_service_fsm_core::profile::Resolved<preserves::IOValue>;

pub fn resolve_backed(input: &BackedInput) -> molten_node_host::error::Result<Resolved> {
    to_iovalue_resolution(molten_service_fsm_core::profile::resolve_backed(input))
}

pub fn resolve_local_default(input: &LocalDefaultInput) -> molten_node_host::error::Result<Resolved> {
    to_iovalue_resolution(molten_service_fsm_core::profile::resolve_local_default(input))
}

fn to_iovalue_resolution(
    resolved: molten_service_fsm_core::denial::Result<molten_service_fsm_core::profile::Resolved>,
) -> molten_node_host::error::Result<Resolved> {
    resolved
        .map_err(molten_node_host::error::Failure::from_kernel)?
        .try_map_values(|value| molten_preserves_shell::iovalue_from_packed(&value))
}

#[cfg(test)]
mod tests;
