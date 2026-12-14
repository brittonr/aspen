// r[impl molten.modularity.fabric_boundary.adapters]
#[path = "parts/adapters/p000/body.rs"]
mod clocks;
#[path = "parts/adapters/p002/body.rs"]
mod faults;
#[path = "parts/adapters/p003/body.rs"]
mod schedulers;
#[path = "parts/adapters/p001/body.rs"]
mod virtualclock;

use std::io::Read;

#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "time mechanisms implement the application-owned typed port contracts"
    )
)]
use molten_transport_fabric::fabric::FabricPortError;
#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "time mechanisms implement the application-owned typed port contracts"
    )
)]
use molten_transport_fabric::fabric::FabricPortResult;

pub use self::clocks::*;
pub use self::faults::*;
pub use self::schedulers::*;
pub use self::virtualclock::*;
use super::*;
