pub use molten_fabric_durability::*;

impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_durability::DurabilityHostDescriptor
    for crate::system_extension::Dispatcher<E>
{
    fn service_id(&self) -> &str {
        &self.manifest().manifest().service_id
    }

    fn generation(&self) -> u64 {
        self.state().generation.get()
    }

    fn bound_port_profile(&self, key: &crate::fabric::FabricPortKey) -> Option<String> {
        self.manifest().binding_for(key).map(|binding| binding.binding.implementation_profile.clone())
    }
}

pub(crate) struct PortOutputRefs {
    pub(crate) output_schema_ref: String,
    pub(crate) output_ref: String,
}

pub(crate) fn unmaterialized_port_output(refs: PortOutputRefs) -> crate::system_extension::PortEffectOutput {
    crate::system_extension::PortEffectOutput {
        output_schema_ref: refs.output_schema_ref,
        output_ref: refs.output_ref,
        materialized_output: None,
    }
}

impl<A: molten_fabric_durability::DurableCommandShell> crate::system_extension::FabricEffectPort
    for molten_fabric_durability::RegisteredDurableEffectPort<A>
{
    fn route(
        &mut self,
        binding: &crate::fabric::CanonicalPortBinding,
        effect: &crate::system_extension::TypedEffectRequest,
    ) -> crate::fabric::BoundaryResult<crate::system_extension::PortEffectOutput> {
        let durable = self.route_effect(binding, effect)?;
        Ok(unmaterialized_port_output(PortOutputRefs {
            output_schema_ref: durable.output_schema_ref,
            output_ref: durable.output_ref,
        }))
    }
}
