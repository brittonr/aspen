//! Assignment-owner persistence. Both mechanisms use the same canonical state and CAS protocol.

use redb::ReadableDatabase;
use redb::ReadableTable;

macro_rules! impl_pending_intent_recovery_methods {
    () => {
        fn abort_pre_effect_intent(
            &mut self,
            target: crate::PendingIntentTarget<'_>,
            lifecycle: &mut dyn crate::ExtensionRoleLifecyclePort,
        ) -> molten_transport_fabric::fabric::BoundaryResult<crate::CurrentAssignment> {
            self.recover(target.assignment_id, |record| record.abort(target.intent_ref, lifecycle))
        }

        fn reconcile_pending_intent(
            &mut self,
            target: crate::PendingIntentTarget<'_>,
            reconciliation: crate::PendingIntentReconciliation<'_>,
        ) -> molten_transport_fabric::fabric::BoundaryResult<crate::ReconciledAssignment> {
            self.recover(target.assignment_id, |record| record.reconcile(target.intent_ref, reconciliation))
        }
    };
}

macro_rules! impl_quarantine_successor_method {
    () => {
        fn initialize_quarantine_successor(
            &mut self,
            proposal: &crate::AssignmentProposal,
            clearance: &crate::QuarantineClearance,
            fencing: &mut dyn crate::FencingAuthorityPort,
        ) -> molten_transport_fabric::fabric::BoundaryResult<crate::CurrentAssignment> {
            let fence = observe_successor_fence(proposal, fencing)?;
            self.initialize_slot(proposal, Some(QuarantineAdmission { clearance, fence }))
        }
    };
}

mod codec;
#[path = "persistence/memory.rs"]
mod inmem;
mod protocol;
mod store;

pub use self::inmem::*;
use self::protocol::*;

const ASSIGNMENTS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("fabric-assignments-v1");
const ROLES: redb::TableDefinition<&str, &str> = redb::TableDefinition::new("fabric-assignment-role-slots-v1");
/// Owner-written quarantine reconciliation records, keyed by quarantined assignment ID. Created on
/// first write, so databases from before this table existed open unchanged.
const RECONCILIATIONS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("fabric-assignment-quarantine-reconciliations-v1");
const STORE_FILE: &str = "assignments.redb";

/// Node-local durable implementation of the existing assignment owner.
///
/// Open with a capability-derived `DurableStoreRoot`, preferably a dedicated ledger subdirectory.
/// Initialization accepts only a pure proposal; every state advance uses `record_intent` and
/// `commit`. Transactions compare the entire expected assignment and intent. Epoch, token,
/// generation and transition history are part of the canonical bytes. Pending intents survive
/// reopen and block current admission and further effects; opening never replays a role effect or
/// repairs old bytes. One same-owner role index (extension/service/role, excluding node) fences
/// superseded IDs. Succession requires an exactly bound, fully released predecessor and advanced
/// epoch/token, or a quarantined predecessor with explicit `QuarantineClearance` evidence.
/// Canonical packed Preserves records are bounded to 4 MiB, with the core's existing 4,096
/// transition-reference and 256-byte identity-token limits. There is no implicit retry, quorum,
/// or hardware-loss durability claim. Unresolved intents are recovered only explicitly:
/// `abort_pre_effect_intent` with definite non-execution evidence, or `reconcile_pending_intent`
/// with confirmed effect evidence or an uncertainty-preserving quarantine. This supplies
/// node-local persistence, not distributed exclusion or operator authorization.
#[derive(Debug)]
pub struct Redb {
    database: redb::Database,
}

impl Redb {
    /// Open or create `assignments.redb` beneath the supplied open capability.
    /// Existing empty or repair-requiring databases fail closed and are never initialized afresh.
    pub fn open(
        root: &molten_local_materialization::local_store::DurableStoreRoot,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Self> {
        let path = molten_local_materialization::local_store::Locator::parse(STORE_FILE)
            .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
        let has_existing_database = root
            .root()
            .entry_kind_optional(&path)
            .map_err(molten_transport_fabric::fabric::BoundaryError::from)?
            .is_some();
        let file = if has_existing_database {
            root.root().open_database_file(&path)
        } else {
            root.root().create_database_file(&path)
        }
        .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
        if has_existing_database && file.metadata().map_err(storage_error)?.len() == 0 {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                "existing assignment database is empty; reconciliation required",
            ));
        }
        let mut builder = redb::Database::builder();
        if has_existing_database {
            builder.set_repair_callback(|session| session.abort());
        }
        let database = builder.create_file(file).map_err(storage_error)?;
        if has_existing_database {
            // A preexisting database without our table is not a new assignment owner.
            let read = database.begin_read().map_err(storage_error)?;
            read.open_table(ASSIGNMENTS).map_err(storage_error)?;
            read.open_table(ROLES).map_err(storage_error)?;
        } else {
            let write = database.begin_write().map_err(storage_error)?;
            write.open_table(ASSIGNMENTS).map_err(storage_error)?;
            write.open_table(ROLES).map_err(storage_error)?;
            write.commit().map_err(uncertain_error)?;
        }
        debug_assert!(!STORE_FILE.is_empty());
        debug_assert!(database.begin_read().is_ok());
        Ok(Self { database })
    }

    fn initialize_slot(
        &mut self,
        proposal: &crate::AssignmentProposal,
        quarantine: Option<QuarantineAdmission<'_>>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<crate::CurrentAssignment> {
        let record = codec::AssignmentRecord::propose(proposal)?;
        let current = record.current()?;
        let bytes = codec::encode_record(&record)?;
        let write = self.database.begin_write().map_err(storage_error)?;
        {
            let mut table = write.open_table(ASSIGNMENTS).map_err(storage_error)?;
            if table.get(proposal.assignment_id.as_str()).map_err(storage_error)?.is_some() {
                return Err(molten_transport_fabric::fabric::BoundaryError::storage(
                    "assignment already exists; initialization cannot overwrite",
                ));
            }
            let key = role_key(&record.assignment)?;
            let mut roles = write.open_table(ROLES).map_err(storage_error)?;
            let predecessor_id = roles.get(key.as_str()).map_err(storage_error)?.map(|value| value.value().to_string());
            let predecessor = predecessor_id
                .as_ref()
                .map(|id| {
                    let bytes = table.get(id.as_str()).map_err(storage_error)?.ok_or_else(|| {
                        molten_transport_fabric::fabric::BoundaryError::malformed("role slot predecessor is missing")
                    })?;
                    let predecessor = codec::decode_record(bytes.value())?;
                    require_key(&predecessor, id)?;
                    predecessor.current()
                })
                .transpose()?;
            let reconciliation = match (&quarantine, &predecessor_id) {
                (Some(_), Some(id)) => {
                    let reconciliations = write.open_table(RECONCILIATIONS).map_err(storage_error)?;
                    let stored = reconciliations.get(id.as_str()).map_err(storage_error)?;
                    stored.map(|bytes| codec::decode_reconciliation(bytes.value(), id)).transpose()?
                }
                _ => None,
            };
            admit_initialization(predecessor.as_ref(), &record.assignment, quarantine, reconciliation.as_ref())?;
            roles.insert(key.as_str(), proposal.assignment_id.as_str()).map_err(storage_error)?;
            table.insert(proposal.assignment_id.as_str(), bytes.as_slice()).map_err(storage_error)?;
        }
        write.commit().map_err(uncertain_error)?;
        debug_assert!(!bytes.is_empty());
        debug_assert_eq!(current.assignment.assignment_id, proposal.assignment_id);
        Ok(current)
    }

    /// Read-modify-write of one role-slot-owning record, plus any reconciliation record it
    /// creates, under a single transaction.
    fn recover<T>(
        &mut self,
        assignment_id: &str,
        resolve: impl FnOnce(
            &mut codec::AssignmentRecord,
        ) -> molten_transport_fabric::fabric::BoundaryResult<codec::Resolution<T>>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<T> {
        let write = self.database.begin_write().map_err(storage_error)?;
        let resolved;
        {
            let mut table = write.open_table(ASSIGNMENTS).map_err(storage_error)?;
            let mut record = {
                let bytes = table.get(assignment_id).map_err(storage_error)?.ok_or_else(|| {
                    molten_transport_fabric::fabric::BoundaryError::storage("assignment missing during recovery")
                })?;
                codec::decode_record(bytes.value())?
            };
            require_key(&record, assignment_id)?;
            let roles = write.open_table(ROLES).map_err(storage_error)?;
            let key = role_key(&record.assignment)?;
            let owner = roles.get(key.as_str()).map_err(storage_error)?;
            require_role(owner.as_ref().map(|owner| owner.value()), &record.assignment)?;
            let resolution = resolve(&mut record)?;
            table.insert(assignment_id, resolution.bytes.as_slice()).map_err(storage_error)?;
            if let Some((_, bytes)) = &resolution.reconciliation {
                let mut reconciliations = write.open_table(RECONCILIATIONS).map_err(storage_error)?;
                reconciliations.insert(assignment_id, bytes.as_slice()).map_err(storage_error)?;
            }
            resolved = resolution.value;
        }
        write.commit().map_err(uncertain_error)?;
        debug_assert!(!assignment_id.is_empty());
        debug_assert!(self.database.begin_read().is_ok());
        Ok(resolved)
    }
}
