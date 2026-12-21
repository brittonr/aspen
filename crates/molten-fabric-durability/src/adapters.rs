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

#[path = "parts/adapters/codec/driver.rs"]
mod driver;
#[path = "parts/adapters/redb/group_commit.rs"]
mod group_commit;
#[path = "parts/adapters/codec/logcodec.rs"]
mod logcodec;
#[path = "parts/adapters/redb/persist.rs"]
mod persist;
#[path = "parts/adapters/codec/publish.rs"]
mod publish;
#[path = "parts/adapters/redb/reconcile.rs"]
mod reconcile;
#[path = "parts/adapters/redb/reopen.rs"]
mod reopen;
#[path = "parts/adapters/codec/simulated.rs"]
mod simulated;
#[path = "parts/adapters/redb/storage.rs"]
mod storage;
#[path = "parts/adapters/redb/types.rs"]
mod types;
#[path = "parts/adapters/codec/wire.rs"]
mod wire;

pub use self::group_commit::DurableHardState;
pub use self::group_commit::GroupCommitBatch;
pub use self::group_commit::GroupCommitReceipt;
use self::logcodec::*;
use self::persist::*;
pub use self::publish::PublicationIoFactory;
pub use self::publish::PublicationSource;
use self::publish::*;
pub use self::reconcile::DatabaseSource;
pub use self::reconcile::ReconciliationReference;
pub use self::reconcile::RedbBackendFactory;
pub use self::reconcile::ReopenFailure;
use self::reconcile::*;
use self::simulated::*;
pub use self::types::RedbDurableStateAdapter;
pub use self::types::SimulatedDurableStateAdapter;
pub use self::types::SimulatedFault;
use self::types::*;
use self::wire::*;
