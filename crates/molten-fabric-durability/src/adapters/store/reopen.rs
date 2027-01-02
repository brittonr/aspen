use crate::adapters::*;

// Explicit reopen and read-back reconciliation of the Redb durable adapter.

impl RedbDurableStateAdapter {
    /// Close and reopen the database, then reconcile the read-back.
    ///
    /// The adapter serves again only when the read-back equals the reference
    /// or the uncertain mutation's state, no repair ran during the reopen, and
    /// a fresh transaction rewriting that content observed its own
    /// synchronization. Otherwise it stays quarantined over the reopened store.
    // r[impl molten.fabric_durability.adapter_quarantine]
    pub fn reopen_and_reconcile(self, reference: ReconciliationReference<'_>) -> Result<Self, ReopenFailure> {
        let Self {
            profile,
            state,
            root,
            database,
            health,
            pending,
            source,
            publication,
            is_reference_trusted,
            is_repair_observed,
        } = self;
        drop(database);
        let is_repaired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let database = open_database(&root, &source, &is_repaired).map_err(|error| ReopenFailure { error })?;
        let mut reopened = Self {
            profile,
            state,
            root,
            database,
            health,
            pending,
            source,
            publication,
            is_reference_trusted,
            is_repair_observed,
        };
        let read_back =
            match load_state(&reopened.database, &reopened.profile.profile, reopened.state.descriptor.clone()) {
                Ok(read_back) => read_back,
                Err(_) => {
                    reopened.health = AdapterHealth::Quarantined(QuarantineReason::CorruptOrInconsistent);
                    return Ok(reopened);
                }
            };
        let is_repaired_now = is_repaired.load(std::sync::atomic::Ordering::Acquire);
        reopened.is_repair_observed |= is_repaired_now;
        if let Err(reason) = reopened.reconcile_against_reference(reference, &read_back, is_repaired_now) {
            reopened.health = AdapterHealth::Quarantined(reason);
            return Ok(reopened);
        }
        if !snapshot_payloads_match(&reopened.root, &read_back) {
            reopened.health = AdapterHealth::Quarantined(QuarantineReason::CorruptOrInconsistent);
            return Ok(reopened);
        }
        let attempt = rewrite_durable_state(&reopened.database, &read_back);
        if let PersistenceClassification::Acknowledged(_) =
            classify_persistence(DurabilityLevel::MachineLoss, attempt.observation)
        {
            reopened.health = AdapterHealth::Serving;
            reopened.state = read_back;
            reopened.pending = None;
            reopened.is_reference_trusted = true;
            debug_assert_eq!(reopened.health, AdapterHealth::Serving);
            debug_assert!(reopened.pending.is_none());
        } else {
            reopened.health = AdapterHealth::Quarantined(QuarantineReason::OutcomeUnknown);
        }
        Ok(reopened)
    }

    fn reconcile_against_reference(
        &self,
        reference: ReconciliationReference<'_>,
        read_back: &DurableState,
        is_repaired_now: bool,
    ) -> Result<ReconciledState, QuarantineReason> {
        match reference {
            ReconciliationReference::SelfConsistent => {
                let inventory = RecoveryInventory {
                    active_generation: read_back.descriptor.generation,
                    expected_schema_ref: read_back.descriptor.value_schema_ref.clone(),
                    permit_repair: false,
                    permit_quarantine: false,
                };
                let consistency = if snapshot_payloads_match(&self.root, read_back) {
                    PayloadConsistency::Consistent
                } else {
                    PayloadConsistency::Mismatch
                };
                reconcile_self_consistent(evaluate_recovery(read_back, &inventory).disposition, consistency)
            }
            ReconciliationReference::Acknowledged | ReconciliationReference::Supplied(_) => {
                let acknowledged = match reference {
                    ReconciliationReference::Supplied(reference) => Some(reference),
                    _ => self.is_reference_trusted.then_some(&self.state),
                };
                reconcile_after_reopen(&ReconciliationInput {
                    acknowledged,
                    pending: self.pending.as_ref(),
                    read_back,
                    is_repair_observed: is_repaired_now,
                })
            }
        }
    }

    /// Explicitly reconcile a store that a local repair reopened, by its own
    /// consistency, so a restarting owner can read it again. A store that opened
    /// without a repair is returned unchanged; the repair stays recorded in
    /// `is_repair_observed`. Reconciliation that does not end serving denies.
    // r[impl molten.fabric_durability.adapter_quarantine]
    pub fn reconcile_repaired_on_open(self) -> molten_node_host::error::Result<Self> {
        if self.health != AdapterHealth::Quarantined(QuarantineReason::RepairedOnOpen) {
            return Ok(self);
        }
        let adapter = self
            .reopen_and_reconcile(ReconciliationReference::SelfConsistent)
            .map_err(|failure| failure.error)?;
        if adapter.health != AdapterHealth::Serving {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "repaired durable storage did not reconcile: {:?}",
                adapter.health
            )));
        }
        Ok(adapter)
    }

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
