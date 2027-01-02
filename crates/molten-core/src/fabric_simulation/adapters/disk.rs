use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedStorageOperation {
    pub operation_id: String,
    pub port_id: String,
    pub owner_node_id: String,
    pub request_ref: String,
    pub phase: crate::world_faults::FaultPhase,
    pub submission_ordinal: u64,
    pub submitted_at_tick: u64,
    pub eligible_at_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedDurableEntry {
    pub entry_id: String,
    pub request_ref: String,
    pub submission_ordinal: u64,
    pub completed_at_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedDurableImage {
    entries: Vec<SimulatedDurableEntry>,
}

impl Default for SimulatedDurableImage {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatedDurableImage {
    /// Durable image with no committed entry.
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub fn entries(&self) -> &[SimulatedDurableEntry] {
        &self.entries
    }

    pub fn request_refs(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.request_ref.clone()).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageIssue {
    SubmittedOverflow { actual: usize, maximum: usize },
    DuplicateOperationId(String),
    UnknownOperation(String),
    NotEligible(String),
    Overflow(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedStorageState {
    submitted: Vec<SimulatedStorageOperation>,
    completed_ids: alloc::collections::BTreeSet<String>,
    durable: SimulatedDurableImage,
    lost_on_crash: Vec<SimulatedStorageOperation>,
}

impl Default for SimulatedStorageState {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatedStorageState {
    /// Storage state with no submitted operation, completion, durable entry, or crash loss.
    pub fn new() -> Self {
        Self {
            submitted: Vec::new(),
            completed_ids: alloc::collections::BTreeSet::new(),
            durable: SimulatedDurableImage::new(),
            lost_on_crash: Vec::new(),
        }
    }

    pub fn submit(&mut self, operation: SimulatedStorageOperation) -> Result<(), StorageIssue> {
        if self.submitted.len() >= MAX_SUBMITTED_OPERATIONS {
            return Err(StorageIssue::SubmittedOverflow {
                actual: self.submitted.len().checked_add(1).ok_or(StorageIssue::Overflow("submitted"))?,
                maximum: MAX_SUBMITTED_OPERATIONS,
            });
        }
        if self.submitted.iter().any(|existing| existing.operation_id == operation.operation_id) {
            return Err(StorageIssue::DuplicateOperationId(operation.operation_id));
        }
        self.submitted.push(operation);
        Ok(())
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub fn hold_completion(&mut self, operation_id: &str, eligible_at_tick: u64) -> Result<(), StorageIssue> {
        let operation = self
            .submitted
            .iter_mut()
            .find(|existing| existing.operation_id == operation_id)
            .ok_or_else(|| StorageIssue::UnknownOperation(operation_id.to_string()))?;
        operation.eligible_at_tick = operation.eligible_at_tick.max(eligible_at_tick);
        Ok(())
    }

    fn head(&self) -> Option<&SimulatedStorageOperation> {
        self.submitted.first()
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub fn eligible_completions(&self, tick: u64) -> Vec<EligibleChoice> {
        let Some(head) = self.head() else {
            return Vec::new();
        };
        if head.eligible_at_tick > tick {
            return Vec::new();
        }
        vec![EligibleChoice {
            kind: SchedulerChoiceKind::StorageCompletion,
            choice_id: storage_completion_choice_id(&head.operation_id),
            node_id: head.owner_node_id.clone(),
            generation: INITIAL_EXTENSION_GENERATION,
            ready_at_tick: head.eligible_at_tick,
        }]
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub fn complete(&mut self, operation_id: &str, tick: u64) -> Result<SimulatedDurableEntry, StorageIssue> {
        let head = self.head().ok_or_else(|| StorageIssue::UnknownOperation(operation_id.to_string()))?;
        if head.operation_id != operation_id {
            return Err(StorageIssue::NotEligible(operation_id.to_string()));
        }
        if head.eligible_at_tick > tick {
            return Err(StorageIssue::NotEligible(operation_id.to_string()));
        }
        let mut operation = self.submitted.remove(0);
        operation.phase = crate::world_faults::FaultPhase::AfterDurableWrite;
        let entry = SimulatedDurableEntry {
            entry_id: operation.operation_id.clone(),
            request_ref: operation.request_ref.clone(),
            submission_ordinal: operation.submission_ordinal,
            completed_at_tick: tick,
        };
        self.completed_ids.insert(operation.operation_id.clone());
        self.durable.entries.push(entry.clone());
        debug_assert!(self.completed_ids.contains(operation_id));
        debug_assert_eq!(entry.completed_at_tick, tick);
        Ok(entry)
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub fn crash_and_recover(&mut self) -> Vec<SimulatedStorageOperation> {
        let lost = self.submitted.drain(..).collect::<Vec<_>>();
        for operation in &lost {
            self.lost_on_crash.push(operation.clone());
        }
        self.completed_ids.clear();
        lost
    }

    pub fn durable_image(&self) -> &SimulatedDurableImage {
        &self.durable
    }

    pub fn submitted(&self) -> &[SimulatedStorageOperation] {
        &self.submitted
    }

    pub fn completed_ids(&self) -> &alloc::collections::BTreeSet<String> {
        &self.completed_ids
    }

    pub fn lost_on_crash(&self) -> &[SimulatedStorageOperation] {
        &self.lost_on_crash
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub fn next_readiness(&self, tick: u64) -> Option<u64> {
        self.head()
            .filter(|operation| operation.eligible_at_tick > tick)
            .map(|operation| operation.eligible_at_tick)
    }
}

pub fn storage_completion_choice_id(operation_id: &str) -> String {
    format!("{COMPLETION_SUFFIX}-{operation_id}")
}
