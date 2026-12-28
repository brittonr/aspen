// r[impl molten.modularity.fabric_boundary.adapters]

#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "durability mechanisms implement the application-owned typed port contract"
    )
)]
use molten_transport_fabric::fabric::FabricPortError;
#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "durability mechanisms implement the application-owned typed port contract"
    )
)]
use molten_transport_fabric::fabric::FabricPortResult;
use redb::ReadableDatabase;
use redb::ReadableTable;

use super::*;

mod codec;
mod store;

pub use self::codec::PublicationIoFactory;
pub use self::codec::PublicationSource;
use self::codec::*;
pub use self::store::DatabaseSource;
pub use self::store::DurableHardState;
pub use self::store::GroupCommitBatch;
pub use self::store::GroupCommitReceipt;
pub use self::store::ReconciliationReference;
pub use self::store::RedbBackendFactory;
pub use self::store::RedbDurableStateAdapter;
pub use self::store::ReopenFailure;
pub use self::store::SimulatedDurableStateAdapter;
pub use self::store::SimulatedFault;
use self::store::*;
