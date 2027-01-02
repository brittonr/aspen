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

pub struct LocalTipLedger {
    database: redb::Database,
}

impl LocalTipLedger {
    pub fn open(storage: &molten_node_host::node_state::Scope) -> molten_node_host::error::Result<Self> {
        if storage.kind() != molten_node_host::node_state::NamespaceKind::Storage {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "local world-head store requires the storage namespace",
            ));
        }
        let path = molten_node_host::node_state::RelativePath::parse(WORLD_HEAD_DATABASE_FILE)?;
        let file = storage.open_database_file(&path)?;
        let database = redb::Database::builder().create_file(file).map_err(ledger_error)?;
        initialize_tables(&database)?;
        Ok(Self { database })
    }

    pub fn transition_receipt(&self, receipt_ref: &str) -> molten_node_host::error::Result<Option<Vec<u8>>> {
        let read = self.database.begin_read().map_err(ledger_error)?;
        let table = read.open_table(WORLD_HEAD_TRANSITIONS_TABLE).map_err(ledger_error)?;
        table.get(receipt_ref).map_err(ledger_error).map(|value| value.map(|guard| guard.value().to_vec()))
    }

    pub const fn database(&self) -> &redb::Database {
        &self.database
    }
}

impl WorldHeadStatePort for LocalTipLedger {
    fn read_head(
        &self,
        branch_id: &molten_core::world_head::TipBranchId,
    ) -> std::result::Result<Option<molten_core::world_head::TipState>, super::TipPortError> {
        read_tip(&self.database, branch_id)
    }

    fn apply_transition<F>(
        &mut self,
        plan: &molten_core::world_head::TipTransitionPlan,
        receipt: &super::CanonicalTipTransitionReceipt,
        recheck: F,
    ) -> std::result::Result<super::TipMutationOutcome, super::TipPortError>
    where
        F: FnOnce(
            Option<&molten_core::world_head::TipState>,
        ) -> std::result::Result<super::TipFreshAdmission, super::TipPortError>,
    {
        let write = self.database.begin_write().map_err(port_ledger_error)?;
        require_local_profile(&write, plan.after.branch_id.as_str())?;
        let observed = {
            let table = write.open_table(WORLD_HEADS_TABLE).map_err(port_ledger_error)?;
            table
                .get(plan.after.branch_id.as_str())
                .map_err(port_ledger_error)?
                .map(|guard| guard.value().to_vec())
                .map(|bytes| super::parse_canonical_tip_state(&bytes).map_err(port_codec_error))
                .transpose()?
        };

        if observed.as_ref() == Some(&plan.after) {
            return Ok(super::TipMutationOutcome::AlreadyApplied);
        }
        if !before_matches(plan.before.as_ref(), observed.as_ref()) {
            return Ok(super::TipMutationOutcome::Stale);
        }
        let fresh = recheck(observed.as_ref())?;
        if !fresh.authentication_passed || !fresh.authority.admitted {
            return Err(super::TipPortError::new(
                "fresh-admission-denied",
                "authentication or authority denied inside the mutation boundary",
            ));
        }
        if fresh.authority.policy_ref != plan.after.policy_ref {
            return Err(super::TipPortError::new(
                "fresh-policy-mismatch",
                "fresh authority policy does not match the transition",
            ));
        }
        let expected_generation = plan.before.as_ref().map_or(0, |state| state.generation);
        if fresh.authority.observed_generation != expected_generation {
            return Ok(super::TipMutationOutcome::Stale);
        }

        let (_, state_bytes) = super::canonical_tip_state(&plan.after).map_err(port_codec_error)?;
        debug_assert!(fresh.authentication_passed && fresh.authority.admitted);
        debug_assert_eq!(fresh.authority.observed_generation, expected_generation);
        {
            let mut heads = write.open_table(WORLD_HEADS_TABLE).map_err(port_ledger_error)?;
            heads.insert(plan.after.branch_id.as_str(), state_bytes.as_slice()).map_err(port_ledger_error)?;
        }
        {
            let mut transitions = write.open_table(WORLD_HEAD_TRANSITIONS_TABLE).map_err(port_ledger_error)?;
            transitions
                .insert(receipt.receipt_ref.as_str(), receipt.bytes.as_slice())
                .map_err(port_ledger_error)?;
        }
        match write.commit() {
            Ok(()) => Ok(super::TipMutationOutcome::Applied),
            Err(_) => Ok(super::TipMutationOutcome::Uncertain),
        }
    }
}

impl WorldHeadConflictPort for LocalTipLedger {
    fn record_conflict(
        &mut self,
        conflict: &molten_core::world_head::TipConflictSet,
        canonical: &super::CanonicalTipConflict,
    ) -> std::result::Result<(), super::TipPortError> {
        let key = conflict_key(&conflict.branch_id, &canonical.conflict_ref);
        let write = self.database.begin_write().map_err(port_ledger_error)?;
        {
            let mut table = write.open_table(WORLD_HEAD_CONFLICTS_TABLE).map_err(port_ledger_error)?;
            if let Some(existing) = table.get(key.as_str()).map_err(port_ledger_error)? {
                if existing.value() != canonical.bytes.as_slice() {
                    return Err(super::TipPortError::new("conflict-record-mismatch", "existing conflict bytes differ"));
                }
                return Ok(());
            }
            table.insert(key.as_str(), canonical.bytes.as_slice()).map_err(port_ledger_error)?;
        }
        write.commit().map_err(port_ledger_error)
    }

    fn read_conflicts(
        &self,
        branch_id: &molten_core::world_head::TipBranchId,
    ) -> std::result::Result<Vec<Vec<u8>>, super::TipPortError> {
        let prefix = format!("{}{CONFLICT_KEY_SEPARATOR}", branch_id.as_str());
        let read = self.database.begin_read().map_err(port_ledger_error)?;
        let table = read.open_table(WORLD_HEAD_CONFLICTS_TABLE).map_err(port_ledger_error)?;
        let mut records = Vec::new();
        for entry in table.iter().map_err(port_ledger_error)? {
            let (key, value) = entry.map_err(port_ledger_error)?;
            if key.value().starts_with(&prefix) {
                if records.len() >= MAX_WORLD_HEAD_CONFLICT_RECORDS {
                    return Err(super::TipPortError::new(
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

impl WorldHeadReconciliationPort for LocalTipLedger {
    fn record_uncertain_transition(
        &mut self,
        plan: &molten_core::world_head::TipTransitionPlan,
        receipt: &super::CanonicalTipTransitionReceipt,
    ) -> std::result::Result<(), super::TipPortError> {
        let write = self.database.begin_write().map_err(port_ledger_error)?;
        {
            let mut table = write.open_table(WORLD_HEAD_UNCERTAIN_TABLE).map_err(port_ledger_error)?;
            table.insert(plan.claim_ref.as_str(), receipt.bytes.as_slice()).map_err(port_ledger_error)?;
        }
        write.commit().map_err(port_ledger_error)
    }
}

fn initialize_tables(database: &redb::Database) -> molten_node_host::error::Result<()> {
    let write = database.begin_write().map_err(ledger_error)?;
    {
        write.open_table(WORLD_HEADS_TABLE).map_err(ledger_error)?;
        write.open_table(WORLD_HEAD_TRANSITIONS_TABLE).map_err(ledger_error)?;
        write.open_table(WORLD_HEAD_CONFLICTS_TABLE).map_err(ledger_error)?;
        write.open_table(WORLD_HEAD_UNCERTAIN_TABLE).map_err(ledger_error)?;
        write.open_table(WITNESS_HIGHEST).map_err(ledger_error)?;
        write.open_table(WITNESS_REQUIRED).map_err(ledger_error)?;
    }
    write.commit().map_err(ledger_error)
}

fn read_tip(
    database: &redb::Database,
    branch_id: &molten_core::world_head::TipBranchId,
) -> std::result::Result<Option<molten_core::world_head::TipState>, super::TipPortError> {
    let read = database.begin_read().map_err(port_ledger_error)?;
    let table = read.open_table(WORLD_HEADS_TABLE).map_err(port_ledger_error)?;
    table
        .get(branch_id.as_str())
        .map_err(port_ledger_error)?
        .map(|guard| super::parse_canonical_tip_state(guard.value()).map_err(port_codec_error))
        .transpose()
}

fn before_matches(
    expected: Option<&molten_core::world_head::TipState>,
    observed: Option<&molten_core::world_head::TipState>,
) -> bool {
    expected == observed
}

fn conflict_key(branch_id: &molten_core::world_head::TipBranchId, conflict_ref: &str) -> String {
    format!("{}{CONFLICT_KEY_SEPARATOR}{conflict_ref}", branch_id.as_str())
}

fn copy_conflict_bytes(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

fn ledger_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world-head store failed: {error}"))
}

fn port_ledger_error(error: impl std::fmt::Display) -> super::TipPortError {
    super::TipPortError::new("world-head-store", error.to_string())
}

fn port_codec_error(error: molten_node_host::error::Failure) -> super::TipPortError {
    super::TipPortError::new("world-head-codec", error.to_string())
}

fn require_local_profile(write: &redb::WriteTransaction, branch: &str) -> std::result::Result<(), super::TipPortError> {
    let highest = write.open_table(WITNESS_HIGHEST).map_err(port_ledger_error)?;
    let required = write.open_table(WITNESS_REQUIRED).map_err(port_ledger_error)?;
    if highest.get(branch).map_err(port_ledger_error)?.is_some()
        || required.get(branch).map_err(port_ledger_error)?.is_some()
    {
        return Err(super::TipPortError::new(
            "witness-profile-downgrade",
            "retained independent witness state requires witnessed finalization",
        ));
    }
    Ok(())
}
