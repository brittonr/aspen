use crate::adapters::*;

pub(in crate::adapters) const STORE_FILE: &str = "fabric-durability.redb";
pub(in crate::adapters) const SNAPSHOT_DIRECTORY: &str = "snapshots";
pub(in crate::adapters) const LOG_TABLE: redb::TableDefinition<u64, &[u8]> =
    redb::TableDefinition::new("fabric_durable_log_v1");
pub(in crate::adapters) const ORDERED_TABLE: redb::TableDefinition<&[u8], &[u8]> =
    redb::TableDefinition::new("fabric_ordered_store_v1");
pub(in crate::adapters) const SNAPSHOT_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("fabric_snapshots_v1");
pub(in crate::adapters) const EFFECT_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("fabric_effect_transactions_v1");
pub(in crate::adapters) const HARD_STATE_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("fabric_hard_state_v1");
pub(in crate::adapters) const HARD_STATE_KEY: &str = "hard_state";

pub(in crate::adapters) const LEVEL_BUFFERED: u8 = 0;
pub(in crate::adapters) const LEVEL_PROCESS_LOSS: u8 = 1;
pub(in crate::adapters) const LEVEL_MACHINE_LOSS: u8 = 2;
pub(in crate::adapters) const SNAPSHOT_KIND_SNAPSHOT: u8 = 0;
pub(in crate::adapters) const SNAPSHOT_KIND_CHECKPOINT: u8 = 1;
pub(in crate::adapters) const PHASE_RESERVED: u8 = 0;
pub(in crate::adapters) const PHASE_COMMITTED: u8 = 1;
pub(in crate::adapters) const PHASE_ABORTED: u8 = 2;
pub(in crate::adapters) const PHASE_EXPIRED: u8 = 3;
pub(in crate::adapters) const PHASE_UNCERTAIN: u8 = 4;
pub(in crate::adapters) const PHASE_RECONCILED_COMMITTED: u8 = 5;
pub(in crate::adapters) const PHASE_RECONCILED_ABORTED: u8 = 6;
pub(in crate::adapters) const LENGTH_PREFIX_BYTES: usize = std::mem::size_of::<u64>();

pub struct RedbDurableStateAdapter {
    pub(in crate::adapters) profile: DurableProfile,
    /// The last acknowledged state. It advances only on acknowledgement.
    pub(in crate::adapters) state: DurableState,
    pub(in crate::adapters) root: molten_local_materialization::local_store::DurableStoreRoot,
    pub(in crate::adapters) database: redb::Database,
    pub(in crate::adapters) health: AdapterHealth,
    /// The state an uncertain mutation would have produced.
    pub(in crate::adapters) pending: Option<DurableState>,
    pub(in crate::adapters) source: DatabaseSource,
    pub(in crate::adapters) publication: PublicationSource,
    /// Whether `state` is a trusted reconciliation reference: false after a
    /// repaired open until a reconciliation succeeds.
    pub(in crate::adapters) is_reference_trusted: bool,
    /// Storage repaired its own structures at an open of this adapter.
    pub(in crate::adapters) is_repair_observed: bool,
}

impl std::fmt::Debug for RedbDurableStateAdapter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedbDurableStateAdapter")
            .field("profile", &self.profile.profile.profile_id)
            .field("namespace", &self.state.descriptor.namespace_id)
            .field("generation", &self.state.descriptor.generation)
            .field("health", &self.health)
            .finish_non_exhaustive()
    }
}

impl RedbDurableStateAdapter {
    /// Open a live journal below an already admitted storage capability.
    pub fn open_root(
        root: molten_local_materialization::local_store::DurableStoreRoot,
        profile: DurableProfile,
        descriptor: DurableNamespaceDescriptor,
    ) -> molten_node_host::error::Result<Self> {
        validate_live_descriptor(&profile, &descriptor)?;
        Self::open_root_with(root, profile, descriptor, DatabaseSource::File, PublicationSource::Linux)
    }
}

pub(in crate::adapters) fn validate_live_descriptor(
    profile: &DurableProfile,
    descriptor: &DurableNamespaceDescriptor,
) -> molten_node_host::error::Result<()> {
    if profile.profile.adapter_kind != DurableAdapterKind::LiveRedb {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "Redb durability adapter requires a live Redb profile",
        ));
    }
    validate_namespace_descriptor(&profile.profile, descriptor)
        .map_err(|issues| adapter_validation_error("namespace", &issues))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimulatedFault {
    CrashBeforeMutation,
    ResponseLostAfterCommit,
    CapacityExhausted,
    DelayCompletion { ticks: u64 },
    ProcessCrash,
    CorruptSnapshot { snapshot_ref: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedDurableStateAdapter {
    pub(in crate::adapters) profile: DurableProfile,
    pub(in crate::adapters) state: DurableState,
    pub(in crate::adapters) simulated_ticks: u64,
}
