use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub request_ref: String,
    pub command_ref: String,
    pub command_schema_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotRestore {
    pub snapshot_ref: String,
    pub application_state_ref: String,
}

/// A committed client command and the log index Raft committed it at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedCommand {
    pub log_index: u64,
    pub command: Command,
}

/// Every log entry through `last_index` that one application step applies.
///
/// Leader no-ops count toward `last_index` but are never commands, so a batch holding only
/// no-ops arrives with no commands. A handler that tracks its own applied index advances it to
/// `last_index` for every batch, which keeps it equal to the Raft applied index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedBatch {
    pub last_index: u64,
    pub commands: Vec<CommittedCommand>,
}

impl CommittedBatch {
    /// A batch of `commands` committed at consecutive indices from `first_index`, with no no-op.
    #[cfg(test)]
    pub(crate) fn contiguous(first_index: u64, commands: impl IntoIterator<Item = Command>) -> Self {
        let commands = (first_index..)
            .zip(commands)
            .map(|(log_index, command)| CommittedCommand { log_index, command })
            .collect::<Vec<_>>();
        let last_index = commands.last().map_or(first_index.saturating_sub(1), |command| command.log_index);
        Self { last_index, commands }
    }
}

pub trait CommittedBatchHandler {
    fn restore_snapshot(&mut self, snapshot: &SnapshotRestore) -> crate::failures::Result<String>;

    /// Apply one committed batch, including a batch of leader no-ops alone.
    fn apply_batch(&mut self, batch: &CommittedBatch) -> crate::failures::Result<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceReplicaConfig {
    pub group_binding_ref: String,
    pub application_manifest_ref: String,
    pub handler_ref: String,
    pub command_schema_refs: std::collections::BTreeSet<String>,
    pub initial_applied_index: u64,
}

pub struct AdmittedReplicaPort<H: CommittedBatchHandler> {
    config: ServiceReplicaConfig,
    last_applied_index: u64,
    handler: H,
}

impl<H: CommittedBatchHandler> AdmittedReplicaPort<H> {
    pub fn new(config: ServiceReplicaConfig, handler: H) -> crate::failures::Result<Self> {
        validate_config(&config)?;
        Ok(Self {
            last_applied_index: config.initial_applied_index,
            config,
            handler,
        })
    }

    pub const fn last_applied_index(&self) -> u64 {
        self.last_applied_index
    }

    pub fn group_binding_ref(&self) -> &str {
        &self.config.group_binding_ref
    }

    pub fn application_manifest_ref(&self) -> &str {
        &self.config.application_manifest_ref
    }

    pub const fn handler(&self) -> &H {
        &self.handler
    }

    pub fn handler_mut(&mut self) -> &mut H {
        &mut self.handler
    }
}

impl<H: CommittedBatchHandler> ReplicaApplicationEffects for AdmittedReplicaPort<H> {
    fn restore_snapshot(&mut self, snapshot: &ReplicaSnapshot) -> crate::failures::Result<String> {
        validate_snapshot(&self.config, self.last_applied_index, snapshot)?;
        let handler_evidence_ref = self.handler.restore_snapshot(&SnapshotRestore {
            snapshot_ref: snapshot.snapshot_ref.clone(),
            application_state_ref: snapshot.application_state_ref.clone(),
        })?;
        crate::codec::validate_content_ref(&handler_evidence_ref)?;
        let receipt_ref =
            crate::codec::canonical_hash(&crate::codec::record("raft-application-snapshot-restore-v1", vec![
                crate::codec::string(&self.config.group_binding_ref),
                crate::codec::string(&self.config.application_manifest_ref),
                crate::codec::string(&self.config.handler_ref),
                crate::codec::string(&snapshot.snapshot_ref),
                crate::codec::u64_value(snapshot.last_included_index),
                crate::codec::string(&snapshot.application_state_ref),
                crate::codec::string(&handler_evidence_ref),
            ]))?;
        self.last_applied_index = snapshot.last_included_index;
        debug_assert!(!receipt_ref.is_empty());
        debug_assert_eq!(self.last_applied_index, snapshot.last_included_index);
        Ok(receipt_ref)
    }

    /// Apply a committed batch. Every batch reaches the handler with its last log index; leader
    /// no-ops are never handed over as commands, so a batch of no-ops alone arrives empty.
    // r[impl molten.consensus.raft_replication_and_recovery_liveness]
    fn apply_committed(&mut self, entries: &[ReplicatedEntry]) -> crate::failures::Result<String> {
        let plan = plan_batch(self.last_applied_index, &self.config.command_schema_refs, entries)?;
        let command_entries = entries.iter().filter(|entry| !entry.is_leader_noop()).collect::<Vec<_>>();
        let batch = CommittedBatch {
            last_index: plan.last_index,
            commands: command_entries
                .iter()
                .map(|entry| CommittedCommand {
                    log_index: entry.index,
                    command: Command {
                        request_ref: entry.request_ref.clone(),
                        command_ref: entry.command_ref.clone(),
                        command_schema_ref: entry.command_schema_ref.clone(),
                    },
                })
                .collect(),
        };
        let handler_evidence_ref = self.handler.apply_batch(&batch)?;
        crate::codec::validate_content_ref(&handler_evidence_ref)?;
        let receipt_ref = receipt_ref(&self.config, &plan, &command_entries, &handler_evidence_ref)?;
        self.last_applied_index = plan.last_index;
        debug_assert!(self.last_applied_index >= plan.first_index);
        debug_assert!(!receipt_ref.is_empty());
        Ok(receipt_ref)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BatchPlan {
    first_index: u64,
    last_index: u64,
}

fn validate_config(config: &ServiceReplicaConfig) -> crate::failures::Result<()> {
    crate::codec::validate_content_ref(&config.group_binding_ref)?;
    crate::codec::validate_content_ref(&config.application_manifest_ref)?;
    crate::codec::validate_content_ref(&config.handler_ref)?;
    if config.command_schema_refs.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft application port requires at least one admitted command schema",
        ));
    }
    for schema_ref in &config.command_schema_refs {
        crate::codec::validate_content_ref(schema_ref)?;
    }
    Ok(())
}

fn validate_snapshot(
    config: &ServiceReplicaConfig,
    last_applied_index: u64,
    snapshot: &ReplicaSnapshot,
) -> crate::failures::Result<()> {
    for reference in [
        &snapshot.snapshot_ref,
        &snapshot.group_binding_ref,
        &snapshot.membership_ref,
        &snapshot.application_state_ref,
    ] {
        crate::codec::validate_content_ref(reference)?;
    }
    if snapshot.group_binding_ref != config.group_binding_ref || snapshot.snapshot_ref != snapshot_ref(snapshot)? {
        return Err(crate::failures::Failure::invalid_harness("live Raft application snapshot identity mismatch"));
    }
    if snapshot.last_included_index <= last_applied_index {
        return Err(crate::failures::Failure::invalid_harness("live Raft application snapshot is stale or duplicated"));
    }
    Ok(())
}

fn plan_batch(
    last_applied_index: u64,
    command_schema_refs: &std::collections::BTreeSet<String>,
    entries: &[ReplicatedEntry],
) -> crate::failures::Result<BatchPlan> {
    let first = entries.first().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("live Raft application port denies an empty committed batch")
    })?;
    let expected_first = last_applied_index
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft application index overflow"))?;
    if first.index != expected_first {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft application batch is duplicated, stale, or noncontiguous",
        ));
    }
    let mut expected_index = expected_first;
    for entry in entries {
        if entry.index != expected_index {
            return Err(crate::failures::Failure::invalid_harness("live Raft application batch contains an index gap"));
        }
        if !entry.is_leader_noop() && !command_schema_refs.contains(&entry.command_schema_ref) {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft application command schema is not admitted",
            ));
        }
        for reference in [&entry.request_ref, &entry.command_ref, &entry.command_schema_ref] {
            crate::codec::validate_content_ref(reference)?;
        }
        expected_index = expected_index
            .checked_add(NEXT_LOG_INDEX_STEP)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft application index overflow"))?;
    }
    let last_index = entries
        .last()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft application batch became empty"))?
        .index;
    debug_assert!(last_index >= first.index);
    debug_assert_eq!(first.index, expected_first);
    Ok(BatchPlan {
        first_index: first.index,
        last_index,
    })
}

/// The receipt of a batch's command entries; batches without a no-op keep their exact bytes.
fn receipt_ref(
    config: &ServiceReplicaConfig,
    plan: &BatchPlan,
    entries: &[&ReplicatedEntry],
    handler_evidence_ref: &str,
) -> crate::failures::Result<String> {
    let entry_refs = entries
        .iter()
        .map(|entry| {
            crate::codec::record("entry", vec![
                crate::codec::u64_value(entry.index),
                crate::codec::string(&entry.request_ref),
                crate::codec::string(&entry.command_ref),
                crate::codec::string(&entry.command_schema_ref),
            ])
        })
        .collect();
    debug_assert!(plan.last_index >= plan.first_index);
    debug_assert!(!handler_evidence_ref.is_empty());
    crate::codec::canonical_hash(&crate::codec::record("raft-application-batch-v1", vec![
        crate::codec::string(&config.application_manifest_ref),
        crate::codec::string(&config.handler_ref),
        crate::codec::u64_value(plan.first_index),
        crate::codec::u64_value(plan.last_index),
        crate::codec::sequence(entry_refs),
        crate::codec::string(handler_evidence_ref),
    ]))
}
