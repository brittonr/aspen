// r[impl molten.modularity.fabric_boundary.adapters]
#[cfg(test)]
mod framing;
mod live;
mod sim;

use self::live::*;
pub use self::sim::*;
use super::*;

fn map_port_result(
    result: molten_node_host::error::Result<Transition>,
) -> molten_transport_fabric::fabric::FabricPortResult<Transition> {
    result.map_err(|error| molten_transport_fabric::fabric::FabricPortError::transport(error.to_string()))
}
