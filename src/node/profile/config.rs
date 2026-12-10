//! Node profile config resolution, decided by `molten_service_fsm_core::profile`, with
//! the node config and resolution receipt handed to shell callers as `IOValue`s.

pub use molten_service_fsm_core::profile::BackedInput;
pub use molten_service_fsm_core::profile::Checked;
pub use molten_service_fsm_core::profile::LocalDefaultInput;
pub use molten_service_fsm_core::profile::Overrides;

/// A resolution whose node config and receipt are `IOValue`s.
pub type Resolved = molten_service_fsm_core::profile::Resolved<preserves::IOValue>;

pub fn resolve_backed(input: &BackedInput) -> crate::failures::Result<Resolved> {
    shell_resolution(molten_service_fsm_core::profile::resolve_backed(input))
}

pub fn resolve_local_default(input: &LocalDefaultInput) -> crate::failures::Result<Resolved> {
    shell_resolution(molten_service_fsm_core::profile::resolve_local_default(input))
}

fn shell_resolution(
    resolved: molten_service_fsm_core::denial::Result<molten_service_fsm_core::profile::Resolved>,
) -> crate::failures::Result<Resolved> {
    resolved
        .map_err(crate::failures::Failure::from_kernel)?
        .try_map_values(|value| crate::codec::iovalue_from_packed(&value))
}

#[cfg(test)]
#[path = "config/tests.rs"]
mod tests;
