use redb::ReadableDatabase;
use redb::ReadableTable;

use super::WorldHeadConflictPort;
use super::WorldHeadReconciliationPort;
use super::WorldHeadStatePort;

const WORLD_HEAD_DATABASE_FILE: &str = "world-heads.redb";
const WORLD_HEADS_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_heads_v1");
const WORLD_HEAD_TRANSITIONS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_head_transitions_v1");
const WORLD_HEAD_CONFLICTS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_head_conflicts_v1");
const WORLD_HEAD_UNCERTAIN_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_head_uncertain_v1");
pub const WITNESS_HIGHEST: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_witness_highest_v1");
pub const WITNESS_REQUIRED: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_witness_required_v1");
const CONFLICT_KEY_SEPARATOR: &str = ":";
/// Conflict sets retained for manual review per branch; reads deny rather than materialize an
/// unbounded list.
pub(crate) const MAX_WORLD_HEAD_CONFLICT_RECORDS: usize = 256;

pub struct LocalWorldHeadStore {
    database: redb::Database,
}

impl LocalWorldHeadStore {
    pub fn open(storage: &molten_node_host::node_state::Scope) -> molten_node_host::error::Result<Self> {
        if storage.kind() != molten_node_host::node_state::NamespaceKind::Storage {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "local world-head store requires the storage namespace",
            ));
        }
        let path = molten_node_host::node_state::RelativePath::parse(WORLD_HEAD_DATABASE_FILE)?;
        let file = storage.open_database_file(&path)?;
        let database = redb::Database::builder().create_file(file).map_err(store_error)?;
        initialize_tables(&database)?;
        Ok(Self { database })
    }

    pub fn transition_receipt(&self, receipt_ref: &str) -> molten_node_host::error::Result<Option<Vec<u8>>> {
        let read = self.database.begin_read().map_err(store_error)?;
        let table = read.open_table(WORLD_HEAD_TRANSITIONS_TABLE).map_err(store_error)?;
        table.get(receipt_ref).map_err(store_error).map(|value| value.map(|guard| guard.value().to_vec()))
    }

    pub const fn database(&self) -> &redb::Database {
        &self.database
    }
}

impl WorldHeadStatePort for LocalWorldHeadStore {
    fn read_head(
        &self,
        branch_id: &molten_core::world_head::WorldBranchId,
    ) -> std::result::Result<Option<molten_core::world_head::WorldHeadState>, super::WorldHeadPortError> {
        read_head(&self.database, branch_id)
    }

    fn apply_transition<F>(
        &mut self,
        plan: &molten_core::world_head::WorldHeadTransitionPlan,
        receipt: &super::CanonicalWorldHeadTransitionReceipt,
        recheck: F,
    ) -> std::result::Result<super::WorldHeadMutationOutcome, super::WorldHeadPortError>
    where
        F: FnOnce(
            Option<&molten_core::world_head::WorldHeadState>,
        ) -> std::result::Result<super::WorldHeadFreshAdmission, super::WorldHeadPortError>,
    {
        let write = self.database.begin_write().map_err(port_store_error)?;
        require_local_profile(&write, plan.after.branch_id.as_str())?;
        let observed = {
            let table = write.open_table(WORLD_HEADS_TABLE).map_err(port_store_error)?;
            table
                .get(plan.after.branch_id.as_str())
                .map_err(port_store_error)?
                .map(|guard| guard.value().to_vec())
                .map(|bytes| super::parse_canonical_world_head_state(&bytes).map_err(port_molten_error))
                .transpose()?
        };

        if observed.as_ref() == Some(&plan.after) {
            return Ok(super::WorldHeadMutationOutcome::AlreadyApplied);
        }
        if !before_matches(plan.before.as_ref(), observed.as_ref()) {
            return Ok(super::WorldHeadMutationOutcome::Stale);
        }
        let fresh = recheck(observed.as_ref())?;
        if !fresh.authentication_passed || !fresh.authority.admitted {
            return Err(super::WorldHeadPortError::new(
                "fresh-admission-denied",
                "authentication or authority denied inside the mutation boundary",
            ));
        }
        if fresh.authority.policy_ref != plan.after.policy_ref {
            return Err(super::WorldHeadPortError::new(
                "fresh-policy-mismatch",
                "fresh authority policy does not match the transition",
            ));
        }
        let expected_generation = plan.before.as_ref().map_or(0, |state| state.generation);
        if fresh.authority.observed_generation != expected_generation {
            return Ok(super::WorldHeadMutationOutcome::Stale);
        }

        let (_, state_bytes) = super::canonical_world_head_state(&plan.after).map_err(port_molten_error)?;
        {
            let mut heads = write.open_table(WORLD_HEADS_TABLE).map_err(port_store_error)?;
            heads.insert(plan.after.branch_id.as_str(), state_bytes.as_slice()).map_err(port_store_error)?;
        }
        {
            let mut transitions = write.open_table(WORLD_HEAD_TRANSITIONS_TABLE).map_err(port_store_error)?;
            transitions
                .insert(receipt.receipt_ref.as_str(), receipt.bytes.as_slice())
                .map_err(port_store_error)?;
        }
        match write.commit() {
            Ok(()) => Ok(super::WorldHeadMutationOutcome::Applied),
            Err(_) => Ok(super::WorldHeadMutationOutcome::Uncertain),
        }
    }
}

impl WorldHeadConflictPort for LocalWorldHeadStore {
    fn record_conflict(
        &mut self,
        conflict: &molten_core::world_head::WorldHeadConflictSet,
        canonical: &super::CanonicalWorldHeadConflict,
    ) -> std::result::Result<(), super::WorldHeadPortError> {
        let key = conflict_key(&conflict.branch_id, &canonical.conflict_ref);
        let write = self.database.begin_write().map_err(port_store_error)?;
        {
            let mut table = write.open_table(WORLD_HEAD_CONFLICTS_TABLE).map_err(port_store_error)?;
            if let Some(existing) = table.get(key.as_str()).map_err(port_store_error)? {
                if existing.value() != canonical.bytes.as_slice() {
                    return Err(super::WorldHeadPortError::new(
                        "conflict-record-mismatch",
                        "existing conflict bytes differ",
                    ));
                }
                return Ok(());
            }
            table.insert(key.as_str(), canonical.bytes.as_slice()).map_err(port_store_error)?;
        }
        write.commit().map_err(port_store_error)
    }

    fn read_conflicts(
        &self,
        branch_id: &molten_core::world_head::WorldBranchId,
    ) -> std::result::Result<Vec<Vec<u8>>, super::WorldHeadPortError> {
        let prefix = format!("{}{CONFLICT_KEY_SEPARATOR}", branch_id.as_str());
        let read = self.database.begin_read().map_err(port_store_error)?;
        let table = read.open_table(WORLD_HEAD_CONFLICTS_TABLE).map_err(port_store_error)?;
        let mut records = Vec::new();
        for entry in table.iter().map_err(port_store_error)? {
            let (key, value) = entry.map_err(port_store_error)?;
            if key.value().starts_with(&prefix) {
                if records.len() >= MAX_WORLD_HEAD_CONFLICT_RECORDS {
                    return Err(super::WorldHeadPortError::new(
                        "conflict-record-limit",
                        "branch conflict records exceed the read bound",
                    ));
                }
                records.push(copy_conflict_bytes(value.value()));
            }
        }
        Ok(records)
    }
}

impl WorldHeadReconciliationPort for LocalWorldHeadStore {
    fn record_uncertain_transition(
        &mut self,
        plan: &molten_core::world_head::WorldHeadTransitionPlan,
        receipt: &super::CanonicalWorldHeadTransitionReceipt,
    ) -> std::result::Result<(), super::WorldHeadPortError> {
        let write = self.database.begin_write().map_err(port_store_error)?;
        {
            let mut table = write.open_table(WORLD_HEAD_UNCERTAIN_TABLE).map_err(port_store_error)?;
            table.insert(plan.claim_ref.as_str(), receipt.bytes.as_slice()).map_err(port_store_error)?;
        }
        write.commit().map_err(port_store_error)
    }
}

fn initialize_tables(database: &redb::Database) -> molten_node_host::error::Result<()> {
    let write = database.begin_write().map_err(store_error)?;
    {
        write.open_table(WORLD_HEADS_TABLE).map_err(store_error)?;
        write.open_table(WORLD_HEAD_TRANSITIONS_TABLE).map_err(store_error)?;
        write.open_table(WORLD_HEAD_CONFLICTS_TABLE).map_err(store_error)?;
        write.open_table(WORLD_HEAD_UNCERTAIN_TABLE).map_err(store_error)?;
        write.open_table(WITNESS_HIGHEST).map_err(store_error)?;
        write.open_table(WITNESS_REQUIRED).map_err(store_error)?;
    }
    write.commit().map_err(store_error)
}

fn read_head(
    database: &redb::Database,
    branch_id: &molten_core::world_head::WorldBranchId,
) -> std::result::Result<Option<molten_core::world_head::WorldHeadState>, super::WorldHeadPortError> {
    let read = database.begin_read().map_err(port_store_error)?;
    let table = read.open_table(WORLD_HEADS_TABLE).map_err(port_store_error)?;
    table
        .get(branch_id.as_str())
        .map_err(port_store_error)?
        .map(|guard| super::parse_canonical_world_head_state(guard.value()).map_err(port_molten_error))
        .transpose()
}

fn before_matches(
    expected: Option<&molten_core::world_head::WorldHeadState>,
    observed: Option<&molten_core::world_head::WorldHeadState>,
) -> bool {
    expected == observed
}

fn conflict_key(branch_id: &molten_core::world_head::WorldBranchId, conflict_ref: &str) -> String {
    format!("{}{CONFLICT_KEY_SEPARATOR}{conflict_ref}", branch_id.as_str())
}

fn copy_conflict_bytes(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

fn store_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world-head store failed: {error}"))
}

fn port_store_error(error: impl std::fmt::Display) -> super::WorldHeadPortError {
    super::WorldHeadPortError::new("world-head-store", error.to_string())
}

fn port_molten_error(error: molten_node_host::error::Failure) -> super::WorldHeadPortError {
    super::WorldHeadPortError::new("world-head-codec", error.to_string())
}

fn require_local_profile(
    write: &redb::WriteTransaction,
    branch: &str,
) -> std::result::Result<(), super::WorldHeadPortError> {
    let highest = write.open_table(WITNESS_HIGHEST).map_err(port_store_error)?;
    let required = write.open_table(WITNESS_REQUIRED).map_err(port_store_error)?;
    if highest.get(branch).map_err(port_store_error)?.is_some()
        || required.get(branch).map_err(port_store_error)?.is_some()
    {
        return Err(super::WorldHeadPortError::new(
            "witness-profile-downgrade",
            "retained independent witness state requires witnessed finalization",
        ));
    }
    Ok(())
}
