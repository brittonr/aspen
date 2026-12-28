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
pub use self::store::ConsensusRoundDurability;
pub use self::store::DatabaseSource;
pub use self::store::DurableHardState;
pub use self::store::DurableStepBatch;
pub use self::store::GroupCommitBatch;
pub use self::store::GroupCommitReceipt;
pub use self::store::MAX_DURABLE_STEP_APPENDS;
pub use self::store::MAX_DURABLE_STEP_BYTES;
pub use self::store::MAX_DURABLE_STEP_MUTATIONS;
pub use self::store::ReconciliationReference;
pub use self::store::RedbBackendFactory;
pub use self::store::RedbDurableStateAdapter;
pub use self::store::ReopenFailure;
pub use self::store::SimulatedDurableStateAdapter;
pub use self::store::SimulatedFault;
pub use self::store::coalesce_step_batches;
pub use self::store::validate_durable_step_batch;
use self::store::*;
