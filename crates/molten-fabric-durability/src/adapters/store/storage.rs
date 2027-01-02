use crate::adapters::*;

impl RedbDurableStateAdapter {
    // r[impl molten.fabric_durability.live_sim_parity]
    pub fn open(
        root_path: &std::path::Path,
        profile: DurableProfile,
        descriptor: DurableNamespaceDescriptor,
    ) -> molten_node_host::error::Result<Self> {
        Self::open_from(root_path, profile, descriptor, DatabaseSource::File, PublicationSource::Linux)
    }

    /// Open over a selected Redb storage source and snapshot publication I/O.
    pub fn open_with(
        root_path: &std::path::Path,
        profile: DurableProfile,
        descriptor: DurableNamespaceDescriptor,
        source: DatabaseSource,
        publication: PublicationSource,
    ) -> molten_node_host::error::Result<Self> {
        Self::open_from(root_path, profile, descriptor, source, publication)
    }

    /// Open the store. A local repair during open, or a snapshot payload that
    /// does not match its identity, opens the adapter quarantined.
    // r[impl molten.fabric_durability.adapter_quarantine]
    pub(in crate::adapters) fn open_from(
        root_path: &std::path::Path,
        profile: DurableProfile,
        descriptor: DurableNamespaceDescriptor,
        source: DatabaseSource,
        publication: PublicationSource,
    ) -> molten_node_host::error::Result<Self> {
        validate_live_descriptor(&profile, &descriptor)?;
        let root = molten_local_materialization::local_store::DurableStoreRoot::open(root_path)?;
        Self::open_root_with(root, profile, descriptor, source, publication)
    }

    pub(in crate::adapters) fn open_root_with(
        root: molten_local_materialization::local_store::DurableStoreRoot,
        profile: DurableProfile,
        descriptor: DurableNamespaceDescriptor,
        source: DatabaseSource,
        publication: PublicationSource,
    ) -> molten_node_host::error::Result<Self> {
        let is_repaired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let database = open_database(&root, &source, &is_repaired)?;
        initialize_tables(&database)?;
        let state = load_state(&database, &profile.profile, descriptor)?;
        let is_repair_observed = is_repaired.load(std::sync::atomic::Ordering::Acquire);
        let health = if is_repair_observed {
            AdapterHealth::Quarantined(QuarantineReason::RepairedOnOpen)
        } else if !snapshot_payloads_match(&root, &state) {
            AdapterHealth::Quarantined(QuarantineReason::CorruptOrInconsistent)
        } else {
            AdapterHealth::Serving
        };
        Ok(Self {
            profile,
            state,
            root,
            database,
            health,
            pending: None,
            source,
            publication,
            is_reference_trusted: health == AdapterHealth::Serving,
            is_repair_observed,
        })
    }

    /// The last acknowledged state. It is never advanced by an unacknowledged
    /// mutation; while quarantined, serving reads are refused.
    pub fn state(&self) -> &DurableState {
        &self.state
    }

    pub fn profile(&self) -> &DurableProfile {
        &self.profile
    }

    // r[impl molten.fabric_durability.durable_log]
    pub fn append(&mut self, request: &AppendRequest) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition = append_log(&self.profile.profile, &self.state, request)
            .map_err(|issues| adapter_validation_error("append", &issues))?;
        let attempt = if transition.outcome == MutationOutcome::Durable {
            persist_log(&self.database, &transition.next.durable_log)
        } else {
            PersistenceAttempt::process_visible()
        };
        self.settle(request.durability, attempt, transition)
    }

    pub fn flush(
        &mut self,
        generation: u64,
        durability: DurabilityLevel,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition = flush_log(&self.profile.profile, &self.state, generation, durability)
            .map_err(|issues| adapter_validation_error("flush", &issues))?;
        let attempt = persist_log(&self.database, &transition.next.durable_log);
        self.settle(durability, attempt, transition)
    }

    pub fn truncate(
        &mut self,
        generation: u64,
        retain_from_sequence: u64,
        authority_ref: Option<&str>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition =
            truncate_log(&self.profile.profile, &self.state, molten_core::fabric_durability::LogTruncationInput {
                generation,
                retain_from_sequence,
                authority_ref,
            })
            .map_err(|issues| adapter_validation_error("truncate", &issues))?;
        let attempt = replace_log(&self.database, &transition.next.durable_log);
        self.settle(DurabilityLevel::MachineLoss, attempt, transition)
    }

    pub fn read_log(&self, sequence: u64) -> molten_node_host::error::Result<Option<&LogRecord>> {
        self.admit(AdapterOperation::Read)?;
        Ok(read_log(&self.state, sequence))
    }

    pub fn scan_log(&self, start_sequence: u64, max_records: u64) -> molten_node_host::error::Result<LogScanPage> {
        self.admit(AdapterOperation::Read)?;
        scan_log(&self.state, molten_core::fabric_durability::LogScanRequest {
            start_sequence,
            max_records,
        })
        .map_err(|issue| adapter_validation_error("log scan", &[issue]))
    }

    // r[impl molten.fabric_durability.ordered_store]
    // r[impl molten.fabric_durability.atomic_batch]
    pub fn apply_batch(&mut self, request: &AtomicBatchRequest) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition = apply_atomic_batch(&self.profile.profile, &self.state, request)
            .map_err(|issues| adapter_validation_error("ordered batch", &issues))?;
        let attempt = persist_ordered_batch(&self.database, request, &transition.next);
        self.settle(request.durability, attempt, transition)
    }

    // r[impl molten.fabric_durability.snapshot_recovery]
    pub fn create_snapshot(
        &mut self,
        request: &SnapshotRequest,
        bytes: &[u8],
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let actual_ref = blake3_ref(bytes);
        if actual_ref != request.content_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "snapshot content ref mismatch: expected={} actual={actual_ref}",
                request.content_ref
            )));
        }
        let transition = create_snapshot(&self.profile.profile, &self.state, request)
            .map_err(|issues| adapter_validation_error("snapshot", &issues))?;
        publish_then_commit_snapshot(self, request, bytes, transition)
    }

    /// Retire snapshots superseded by `keep_snapshot_ref`. Metadata commits before payload files
    /// are removed, so a crash in between leaves only an unreferenced payload.
    // r[impl molten.fabric_durability.snapshot_compaction]
    pub fn retire_superseded_snapshots(
        &mut self,
        generation: u64,
        keep_snapshot_ref: &str,
        authority_ref: Option<&str>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition = retire_superseded_snapshots(
            &self.profile.profile,
            &self.state,
            generation,
            keep_snapshot_ref,
            authority_ref,
        )
        .map_err(|issues| adapter_validation_error("snapshot retirement", &issues))?;
        let mut retired = self
            .state
            .snapshots
            .values()
            .filter(|snapshot| !transition.next.snapshots.contains_key(&snapshot.snapshot_ref))
            .cloned()
            .collect::<Vec<_>>();
        let attempt = remove_snapshot_metadata(&self.database, &retired);
        let envelope = self.settle(DurabilityLevel::MachineLoss, attempt, transition)?;
        // Retire every metadata row, but unlink each unreferenced content-addressed payload once.
        retired.sort_unstable_by(|left, right| left.content_ref.cmp(&right.content_ref));
        retired.dedup_by(|left, right| left.content_ref == right.content_ref);
        for snapshot in &retired {
            if self.state.snapshots.values().all(|kept| kept.content_ref != snapshot.content_ref) {
                let relative = format!("{SNAPSHOT_DIRECTORY}/{}.bin", snapshot_file_stem(&snapshot.content_ref)?);
                self.root
                    .root()
                    .remove_file(&molten_local_materialization::local_store::Locator::parse(&relative)?)?;
            }
        }
        Ok(envelope)
    }

    /// Truncate durable records that a valid snapshot covers.
    // r[impl molten.fabric_durability.snapshot_compaction]
    pub fn truncate_snapshot_covered(
        &mut self,
        generation: u64,
        snapshot_ref: &str,
        retain_from_sequence: u64,
        authority_ref: Option<&str>,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition = truncate_snapshot_covered(
            &self.profile.profile,
            &self.state,
            &molten_core::fabric_durability::CoveredTruncationInput {
                generation,
                snapshot_ref,
                retain_from_sequence,
                authority_ref,
            },
        )
        .map_err(|issues| adapter_validation_error("covered truncation", &issues))?;
        let attempt = remove_log_before(&self.database, retain_from_sequence);
        self.settle(DurabilityLevel::MachineLoss, attempt, transition)
    }

    pub fn restore_snapshot(
        &self,
        snapshot_ref: &str,
        target_generation: u64,
    ) -> molten_node_host::error::Result<CheckpointRestorePlan> {
        Ok(self.load_snapshot_bytes(snapshot_ref, target_generation)?.0)
    }

    pub fn load_snapshot_bytes(
        &self,
        snapshot_ref: &str,
        target_generation: u64,
    ) -> molten_node_host::error::Result<(CheckpointRestorePlan, Vec<u8>)> {
        self.admit(AdapterOperation::Read)?;
        let snapshot = self
            .state
            .snapshots
            .get(snapshot_ref)
            .ok_or_else(|| adapter_validation_error("snapshot restore", &[DurabilityIssue::SnapshotNotFound]))?;
        let relative = format!("{SNAPSHOT_DIRECTORY}/{}.bin", snapshot_file_stem(&snapshot.content_ref)?);
        let bytes = self.root.root().read(&molten_local_materialization::local_store::Locator::parse(&relative)?)?;
        let actual_ref = blake3_ref(&bytes);
        let plan = plan_snapshot_restore(&self.state, molten_core::fabric_durability::SnapshotRestoreInput {
            snapshot_ref,
            target_generation,
            expected_content_ref: &actual_ref,
        })
        .map_err(|issues| adapter_validation_error("snapshot restore", &issues))?;
        Ok((plan, bytes))
    }

    // r[impl molten.fabric_durability.effect_transaction]
    pub fn apply_effect(
        &mut self,
        command: &EffectTransactionCommand,
    ) -> molten_node_host::error::Result<TransitionEnvelope> {
        self.admit(AdapterOperation::Mutation)?;
        let transition = apply_effect_transaction(&self.profile.profile, &self.state, command)
            .map_err(|issues| adapter_validation_error("effect transaction", &issues))?;
        let attempt = persist_effect(&self.database, command, &transition.next);
        self.settle(DurabilityLevel::MachineLoss, attempt, transition)
    }

    pub fn recovery(&self, inventory: &RecoveryInventory) -> molten_node_host::error::Result<RecoveryEnvelope> {
        self.admit(AdapterOperation::Read)?;
        recovery_decision(&self.profile, &self.state, evaluate_recovery(&self.state, inventory))
    }

    pub fn status(&self) -> molten_node_host::error::Result<DurableStatusReadback> {
        self.admit(AdapterOperation::Status)?;
        durable_status_readback(&self.profile, &self.state)
    }
}
