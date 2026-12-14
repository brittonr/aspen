//! Application shell for admitted durable effect routing.

#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the shell visibly composes durable contracts with system-extension effect routing"
    )
)]

use std::collections::BTreeMap;

use molten_node_host::error::Failure;
use molten_node_host::error::Result;
use molten_transport_fabric::fabric::FabricPortError;
use molten_transport_fabric::fabric::FabricPortResult;

use super::*;

// r[impl molten.modularity.fabric_boundary.shell]

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableEffectOutput {
    pub output_schema_ref: String,
    pub output_ref: String,
}

pub struct RegisteredDurableEffectPort<A: DurableCommandShell> {
    adapter: A,
    requests: BTreeMap<String, DurablePortCommand>,
}

impl<A: DurableCommandShell> RegisteredDurableEffectPort<A> {
    pub fn new(adapter: A) -> Self {
        Self {
            adapter,
            requests: BTreeMap::new(),
        }
    }

    pub fn register(&mut self, request_ref: String, command: DurablePortCommand) -> Result<()> {
        molten_preserves_shell::validate_content_ref(&request_ref)?;
        if self.requests.insert(request_ref.clone(), command).is_some() {
            return Err(Failure::invalid_harness(format!("durable request {request_ref} is already registered")));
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
    ) -> FabricPortResult<DurableEffectOutput> {
        if binding.binding.implementation_profile != self.adapter.profile_id() {
            return Err(FabricPortError::malformed("durable effect profile substitution denied"));
        }
        match &effect.target {
            molten_core::system_extension::EffectTarget::FabricPort(key) if key == &binding.binding.key => {}
            molten_core::system_extension::EffectTarget::FabricPort(_) => {
                return Err(FabricPortError::malformed("durable effect target does not match its bound port"));
            }
            molten_core::system_extension::EffectTarget::Ambient(_) => {
                return Err(FabricPortError::malformed("ambient effect cannot route through a durable port"));
            }
        }
        let command = self
            .requests
            .get(&effect.request_ref)
            .cloned()
            .ok_or_else(|| FabricPortError::malformed("durable effect request is not registered"))?;
        if binding.binding.key.port_id != command.port_id() {
            return Err(FabricPortError::malformed("durable effect command does not match its bound port"));
        }
        if effect.generation.get() != command.generation() {
            return Err(FabricPortError::malformed("durable effect generation does not match its registered command"));
        }
        let transition = self.adapter.execute_command(&command)?;
        Ok(DurableEffectOutput {
            output_schema_ref: effect.output_schema_ref.clone(),
            output_ref: transition.transition_ref,
        })
    }
}
