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

macro_rules! impl_transport_effect_port {
    ([$($generics:tt)*], $ty:ty) => {
        impl<$($generics)*> crate::system_extension::FabricEffectPort for $ty {
            fn route(
                &mut self,
                binding: &crate::fabric::CanonicalPortBinding,
                effect: &crate::system_extension::TypedEffectRequest,
            ) -> crate::fabric::BoundaryResult<crate::system_extension::PortEffectOutput> {
                let output = self.route_effect(binding, effect)?;
                Ok(crate::fabric_durability::unmaterialized_port_output(
                    crate::fabric_durability::PortOutputRefs {
                        output_schema_ref: output.output_schema_ref,
                        output_ref: output.output_ref,
                    },
                ))
            }
        }
    };
}

impl_transport_effect_port!([A: molten_fabric_transport::TransportCommandShell], molten_fabric_transport::RegisteredChannelEffectPort<A>);
impl_transport_effect_port!([], molten_fabric_transport::Registered);
