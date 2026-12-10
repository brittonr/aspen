// r[impl molten.modularity.fabric_boundary.adapters]
#[cfg(test)]
#[path = "parts/adapters/tests/framing.rs"]
mod framing;
#[path = "parts/adapters/p001/body.rs"]
mod live;
#[path = "parts/adapters/p000/body.rs"]
mod sim;

use self::live::*;
pub use self::sim::*;
use super::*;
#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "transport mechanisms implement the application-owned typed port contract"
    )
)]
use crate::fabric::FabricPortError;
#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "transport mechanisms implement the application-owned typed port contract"
    )
)]
use crate::fabric::FabricPortResult;
