//! Application shell for admitted durable effect routing.

use super::*;

// r[impl molten.modularity.fabric_boundary.shell]

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableEffectOutput {
    pub output_schema_ref: String,
    pub output_ref: String,
}

pub struct RegisteredDurableEffectPort<A: DurableCommandShell> {
    adapter: A,
    requests: std::collections::BTreeMap<String, DurablePortCommand>,
}

impl<A: DurableCommandShell> RegisteredDurableEffectPort<A> {
    pub fn new(adapter: A) -> Self {
        Self {
            adapter,
            requests: std::collections::BTreeMap::new(),
        }
    }

    pub fn register(
        &mut self,
        request_ref: String,
        command: DurablePortCommand,
    ) -> molten_node_host::error::Result<()> {
        molten_preserves_shell::validate_content_ref(&request_ref)?;
        if self.requests.insert(request_ref.clone(), command).is_some() {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "durable request {request_ref} is already registered"
            )));
        }
        Ok(())
    }

    pub fn adapter(&self) -> &A {
        &self.adapter
    }

    // r[impl molten.fabric_durability.port_contracts]
    pub fn route_effect(
        &mut self,
        binding: &molten_transport_fabric::fabric::CanonicalPortBinding,
        effect: &molten_core::system_extension::TypedEffectRequest,
    ) -> molten_transport_fabric::fabric::BoundaryResult<DurableEffectOutput> {
        if binding.binding.implementation_profile != self.adapter.profile_id() {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                "durable effect profile substitution denied",
            ));
        }
        match &effect.target {
            molten_core::system_extension::EffectTarget::FabricPort(key) if key == &binding.binding.key => {}
            molten_core::system_extension::EffectTarget::FabricPort(_) => {
                return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                    "durable effect target does not match its bound port",
                ));
            }
            molten_core::system_extension::EffectTarget::Ambient(_) => {
                return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                    "ambient effect cannot route through a durable port",
                ));
            }
        }
        let command = self.requests.get(&effect.request_ref).cloned().ok_or_else(|| {
            molten_transport_fabric::fabric::BoundaryError::malformed("durable effect request is not registered")
        })?;
        if binding.binding.key.port_id != command.port_id() {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                "durable effect command does not match its bound port",
            ));
        }
        if effect.generation.get() != command.generation() {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                "durable effect generation does not match its registered command",
            ));
        }
        let transition = self.adapter.execute_command(&command)?;
        debug_assert_eq!(binding.binding.key.port_id, command.port_id());
        debug_assert_eq!(effect.generation.get(), command.generation());
        Ok(DurableEffectOutput {
            output_schema_ref: effect.output_schema_ref.clone(),
            output_ref: transition.transition_ref,
        })
    }
}
