//! Application-owned transport command capability.

// r[impl molten.modularity.fabric_boundary.ports]

pub trait TransportCommandShell {
    fn profile_id(&self) -> &str;
    fn execute_command(
        &mut self,
        command: &super::TransportCommand,
    ) -> molten_transport_fabric::fabric::FabricPortResult<super::Transition>;
}
