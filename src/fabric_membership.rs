pub use molten_fabric_membership::*;

impl<E: crate::system_extension::SystemExtensionExecutor> molten_fabric_membership::MembershipHostDescriptor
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
