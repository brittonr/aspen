use molten_world_head::WorldHeadStatePort;
use redb::ReadableDatabase;

mod outbox;
mod transaction;

pub(super) const WORLD_HEADS_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_heads_v1");
pub(super) const PROMOTIONS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_promotions_v1");
pub(super) const RESERVATIONS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_release_reservations_v1");
pub(super) const ATTEMPTS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_release_attempts_v1");
pub(super) const PROMOTION_IDENTITIES_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_promotion_identities_v1");
/// Single-use grant nonces, each mapped to the canonical grant record that consumed it.
pub(super) const CONSUMED_GRANTS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_promotion_consumed_grants_v1");

pub struct LocalWorldPromotionStore {
    pub(super) heads: molten_world_head::LocalWorldHeadStore,
}

impl LocalWorldPromotionStore {
    pub fn open(storage: &molten_node_host::node_state::Scope) -> molten_node_host::error::Result<Self> {
        let heads = molten_world_head::LocalWorldHeadStore::open(storage)?;
        initialize_tables(heads.database())?;
        Ok(Self { heads })
    }

    pub(super) const fn database(&self) -> &redb::Database {
        self.heads.database()
    }

    pub fn read_head(
        &self,
        branch_id: &molten_core::world_head::WorldBranchId,
    ) -> molten_node_host::error::Result<Option<molten_core::world_head::WorldHeadState>> {
        self.heads.read_head(branch_id).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("world head read failed: {error}"))
        })
    }

    #[cfg(test)]
    pub(crate) fn head_store_mut(&mut self) -> &mut molten_world_head::LocalWorldHeadStore {
        &mut self.heads
    }
}

fn initialize_tables(database: &redb::Database) -> molten_node_host::error::Result<()> {
    let write = database.begin_write().map_err(store_error)?;
    {
        write.open_table(PROMOTIONS_TABLE).map_err(store_error)?;
        write.open_table(RESERVATIONS_TABLE).map_err(store_error)?;
        write.open_table(ATTEMPTS_TABLE).map_err(store_error)?;
        write.open_table(PROMOTION_IDENTITIES_TABLE).map_err(store_error)?;
        write.open_table(CONSUMED_GRANTS_TABLE).map_err(store_error)?;
    }
    write.commit().map_err(store_error)
}

pub(super) fn store_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness_context("world promotion store failed", error)
}
