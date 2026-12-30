pub use molten_fabric_transport::*;

impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_transport::TransportHostDescriptor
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

impl<A: molten_fabric_transport::TransportCommandShell> crate::system_extension::FabricEffectPort
    for molten_fabric_transport::RegisteredTransportEffectPort<A>
{
    fn route(
        &mut self,
        binding: &crate::fabric::CanonicalPortBinding,
        effect: &crate::system_extension::TypedEffectRequest,
    ) -> crate::fabric::FabricPortResult<crate::system_extension::PortEffectOutput> {
        let output = self.route_effect(binding, effect)?;
        Ok(crate::system_extension::PortEffectOutput {
            output_schema_ref: output.output_schema_ref,
            output_ref: output.output_ref,
            materialized_output: None,
        })
    }
}

impl crate::system_extension::FabricEffectPort for molten_fabric_transport::Registered {
    fn route(
        &mut self,
        binding: &crate::fabric::CanonicalPortBinding,
        effect: &crate::system_extension::TypedEffectRequest,
    ) -> crate::fabric::FabricPortResult<crate::system_extension::PortEffectOutput> {
        let output = self.route_effect(binding, effect)?;
        Ok(crate::system_extension::PortEffectOutput {
            output_schema_ref: output.output_schema_ref,
            output_ref: output.output_ref,
            materialized_output: None,
        })
    }
}
