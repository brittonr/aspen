//! Internal helper functions for [`super::ExtensionClockContext`].

use super::super::*;

pub(super) fn bound_port_profile<H: super::TimeHostDescriptor>(host: &H, port_id: &str) -> Option<String> {
    host.bound_port_profile(&molten_transport_fabric::fabric::FabricPortKey {
        port_id: port_id.to_string(),
        version: if port_id == FABRIC_SCHEDULER_PORT_ID {
            FABRIC_SCHEDULER_PORT_VERSION
        } else {
            FABRIC_TIME_PORT_VERSION
        }
        .to_string(),
    })
}

pub(super) fn ensure_bound_profile(
    bound_profile: &Option<String>,
    profile: &AdmittedTimeProfile,
    port: &str,
) -> molten_node_host::error::Result<()> {
    let Some(bound_profile) = bound_profile else {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "system extension has no admitted {port} fabric port binding"
        )));
    };
    if bound_profile != &profile.profile_id {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "system extension {port} profile {bound_profile} does not admit requested profile {}",
            profile.profile_id
        )));
    }
    Ok(())
}

pub(super) fn scheduler_command_key(command: &SchedulerCommand) -> &RunnableKey {
    match command {
        SchedulerCommand::Wake { key, .. }
        | SchedulerCommand::Cancel { key }
        | SchedulerCommand::Block { key }
        | SchedulerCommand::Yield { key }
        | SchedulerCommand::Complete { key } => key,
    }
}

pub(super) fn core_error(label: &str, error: impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} failed: {error:?}"))
}
