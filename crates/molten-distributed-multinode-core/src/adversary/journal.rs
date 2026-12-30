//! Simulated durable storage, node lifecycle, lease, and observation state.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReplicatedEntry {
    pub(super) seq: u64,
    pub(super) epoch: u64,
    pub(super) command_id: String,
    pub(super) actor_id: String,
    pub(super) delta: i64,
    pub(super) after_value: i64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct DurableStore {
    pub(super) snapshot_seq: u64,
    pub(super) snapshot_values: std::collections::BTreeMap<String, i64>,
    pub(super) log: Vec<ReplicatedEntry>,
    pub(super) applied_commands: std::collections::BTreeSet<String>,
    pub(super) pending_out_of_order: std::collections::BTreeMap<u64, ReplicatedEntry>,
}

impl DurableStore {
    pub(super) fn wipe(&mut self) {
        self.snapshot_seq = 0;
        self.snapshot_values.clear();
        self.log.clear();
        self.applied_commands.clear();
        self.pending_out_of_order.clear();
    }

    pub(super) fn current_value(&self, actor_id: &str) -> i64 {
        if let Some(last) = self.log.iter().rev().find(|e| e.actor_id == actor_id) {
            return last.after_value;
        }
        self.snapshot_values.get(actor_id).copied().unwrap_or(0)
    }

    pub(super) fn last_seq(&self) -> u64 {
        self.log.last().map_or(self.snapshot_seq, |e| e.seq)
    }

    /// Applies an entry strictly in contiguous log-prefix order, buffering out-of-order arrivals.
    pub(super) fn apply_entry(&mut self, entry: ReplicatedEntry) -> bool {
        if self.applied_commands.contains(&entry.command_id) || entry.seq <= self.last_seq() {
            return false;
        }
        let expected_next = self.last_seq().saturating_add(1);
        if entry.seq > expected_next {
            self.pending_out_of_order.entry(entry.seq).or_insert(entry);
            return false;
        }
        self.applied_commands.insert(entry.command_id.clone());
        self.log.push(entry);
        while let Some(next_entry) = self.pending_out_of_order.remove(&self.last_seq().saturating_add(1)) {
            if !self.applied_commands.contains(&next_entry.command_id) {
                self.applied_commands.insert(next_entry.command_id.clone());
                self.log.push(next_entry);
            }
        }
        true
    }

    pub(super) fn compact_snapshot(&mut self, actor_id: &str) {
        let val = self.current_value(actor_id);
        let seq = self.last_seq();
        self.snapshot_seq = seq;
        self.snapshot_values.insert(actor_id.to_string(), val);
        self.log.retain(|e| e.seq > seq);
    }

    pub(super) fn install_snapshot_and_log(&mut self, donor: &DurableStore) {
        self.snapshot_seq = donor.snapshot_seq;
        self.snapshot_values = donor.snapshot_values.clone();
        self.log = donor.log.clone();
        self.applied_commands = donor.applied_commands.clone();
        self.pending_out_of_order.clear();
    }
}

#[derive(Clone, Debug)]
pub(super) struct SimLease {
    pub(super) owner: usize,
    pub(super) epoch: u64,
    pub(super) expires_at: u64,
}

#[derive(Clone, Debug)]
pub(super) struct SimNode {
    pub(super) name: String,
    pub(super) alive: bool,
    pub(super) durable: DurableStore,
    pub(super) volatile_dirty_buffer: Vec<String>,
    pub(super) allowed_effects: std::collections::BTreeSet<&'static str>,
}

impl SimNode {
    pub(super) fn new(name: String) -> Self {
        let mut allowed = std::collections::BTreeSet::new();
        allowed.insert("kv.read");
        allowed.insert("kv.write");
        allowed.insert("telemetry.emit");
        Self {
            name,
            alive: true,
            durable: DurableStore::default(),
            volatile_dirty_buffer: Vec::new(),
            allowed_effects: allowed,
        }
    }

    pub(super) fn sigkill(&mut self) {
        self.alive = false;
        self.volatile_dirty_buffer.clear();
    }

    pub(super) fn restart(&mut self, dirty: bool) {
        self.alive = true;
        self.volatile_dirty_buffer.clear();
        if dirty {
            self.volatile_dirty_buffer.push("recovered-after-dirty-restart".into());
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct ActiveOwnershipObservation {
    pub(super) tick: u64,
    pub(super) actor_id: String,
    pub(super) owner: String,
    pub(super) epoch: u64,
}

#[derive(Clone, Debug)]
pub(super) struct AckedWrite {
    pub(super) seq: u64,
    pub(super) command_id: String,
    pub(super) delta: i64,
    pub(super) expected_after_value: i64,
}

pub(super) fn catch_up_node(nodes: &mut [SimNode], target_idx: usize) {
    let target_seq = nodes[target_idx].durable.last_seq();
    let best_idx = (0..nodes.len())
        .filter(|&i| i != target_idx && nodes[i].alive && nodes[i].durable.last_seq() > target_seq)
        .max_by_key(|&i| nodes[i].durable.last_seq());
    if let Some(donor_idx) = best_idx {
        let donor = nodes[donor_idx].durable.clone();
        nodes[target_idx].durable.install_snapshot_and_log(&donor);
    }
}
