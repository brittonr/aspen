//! Application shell for admitted transport effect routing.

#![allow(
    tigerstyle::path_segment_repetition,
    reason = "the shell visibly composes transport contracts with system-extension effect routing"
)]

use super::*;

// r[impl molten.modularity.fabric_boundary.shell]

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportEffectOutput {
    pub output_schema_ref: String,
    pub output_ref: String,
}

pub struct RegisteredTransportEffectPort<A: TransportCommandShell> {
    adapter: A,
    context: ExtensionContext,
    profile: Profile,
    requests: std::collections::BTreeMap<String, TransportCommand>,
    /// Registered requests already handed to the adapter; each executes at most once.
    consumed_requests: std::collections::BTreeSet<String>,
}

impl<A: TransportCommandShell> RegisteredTransportEffectPort<A> {
    pub fn new(adapter: A, context: ExtensionContext, profile: Profile) -> molten_node_host::error::Result<Self> {
        if adapter.profile_id() != profile.profile.profile_id {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "registered transport adapter profile mismatch",
            ));
        }
        Ok(Self {
            adapter,
            context,
            profile,
            requests: std::collections::BTreeMap::new(),
            consumed_requests: std::collections::BTreeSet::new(),
        })
    }

    pub fn register(&mut self, request_ref: String, command: TransportCommand) -> molten_node_host::error::Result<()> {
        molten_preserves_shell::validate_content_ref(&request_ref)?;
        if self.requests.insert(request_ref.clone(), command).is_some() {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "transport request {request_ref} is already registered"
            )));
        }
        Ok(())
    }

    pub fn adapter(&self) -> &A {
        &self.adapter
    }

    pub(crate) fn adapter_mut(&mut self) -> &mut A {
        &mut self.adapter
    }

    pub(crate) fn registered_command(
        &self,
        request_ref: &str,
    ) -> molten_transport_fabric::fabric::FabricPortResult<&TransportCommand> {
        self.requests.get(request_ref).ok_or_else(|| {
            molten_transport_fabric::fabric::FabricPortError::malformed("transport effect request is not registered")
        })
    }

    pub(crate) fn execute_effect(
        &mut self,
        binding: &molten_transport_fabric::fabric::CanonicalPortBinding,
        effect: &molten_core::system_extension::TypedEffectRequest,
    ) -> molten_transport_fabric::fabric::FabricPortResult<(TransportCommand, Transition)> {
        if binding.binding.key.port_id != FABRIC_TRANSPORT_PORT_ID
            || binding.binding.key.version != FABRIC_TRANSPORT_PORT_VERSION
        {
            return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                "transport effect routed through the wrong fabric port",
            ));
        }
        if binding.binding.implementation_profile != self.adapter.profile_id() {
            return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                "transport effect profile substitution denied",
            ));
        }
        match &effect.target {
            molten_core::system_extension::EffectTarget::FabricPort(key) if key == &binding.binding.key => {}
            molten_core::system_extension::EffectTarget::FabricPort(_) => {
                return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                    "transport effect target does not match its bound port",
                ));
            }
            molten_core::system_extension::EffectTarget::Ambient(_) => {
                return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                    "ambient effect cannot route through a transport port",
                ));
            }
        }
        if self.consumed_requests.contains(&effect.request_ref) {
            return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                "transport effect request replay denied",
            ));
        }
        let command = self.registered_command(&effect.request_ref)?.clone();
        self.context
            .admit_command(&self.profile, &command, effect.accounted_bytes)
            .map_err(molten_transport_fabric::fabric::FabricPortError::from)?;
        if effect.generation.get() != command.generation() {
            return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                "transport effect generation does not match its registered command",
            ));
        }
        // Consume before the adapter effect: a lost result never authorizes a second execution.
        // r[impl molten.runtime_spine.admission_and_capability_hardening]
        self.consumed_requests.insert(effect.request_ref.clone());
        let transition = self.adapter.execute_command(&command)?;
        Ok((command, transition))
    }
    // r[impl molten.fabric_transport.port_contract]
    // r[impl molten.fabric_transport.session_streams]
    pub fn route_effect(
        &mut self,
        binding: &molten_transport_fabric::fabric::CanonicalPortBinding,
        effect: &molten_core::system_extension::TypedEffectRequest,
    ) -> molten_transport_fabric::fabric::FabricPortResult<TransportEffectOutput> {
        let (_command, transition) = self.execute_effect(binding, effect)?;
        Ok(TransportEffectOutput {
            output_schema_ref: effect.output_schema_ref.clone(),
            output_ref: transition.transition_ref,
        })
    }
}
