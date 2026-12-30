// r[impl molten.modularity.fabric_boundary.adapters]
#[cfg(test)]
mod framing;
mod live;
mod sim;

#[allow(
    tigerstyle::non_trait_imports,
    reason = "transport mechanisms implement the application-owned typed port contract"
)]
use molten_transport_fabric::fabric::FabricPortError;
#[allow(
    tigerstyle::non_trait_imports,
    reason = "transport mechanisms implement the application-owned typed port contract"
)]
use molten_transport_fabric::fabric::FabricPortResult;

use self::live::*;
pub use self::sim::*;
use super::*;
