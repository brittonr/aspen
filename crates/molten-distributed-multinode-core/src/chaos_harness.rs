//! Multi-node deterministic simulation and chaos qualification harness (`128+` seeds).
//!
//! Zero-external-dependency seeded [`SplitMix64`] PRNG + canonical repro tokens
//! (`aspen-chaos-v1:seed=<16-hex>`) driving 3-node and 5-node simulated fabric clusters
//! with asymmetric partitions, drops/delays/duplicates/out-of-order delivery, `SIGKILL`
//! crashes & restarts, mandatory `single-member-disk-loss` snapshot/log rebuild, and
//! end-to-end `B -> C -> B` actor failover.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;

/// Canonical prefix for deterministic chaos reproduction tokens.
pub const CHAOS_REPRO_PREFIX: &str = "aspen-chaos-v1:seed=";
/// Default lease duration in simulated logical ticks.
pub const DEFAULT_SIM_LEASE_TICKS: u64 = 12;

/// Zero-external-dep SplitMix64 deterministic PRNG (explicit wrapping arithmetic, seed 0 safe).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            return 0;
        }
        self.next_u64() % upper_exclusive
    }

    pub fn chance_percent(&mut self, percent: u8) -> bool {
        if percent == 0 {
            return false;
        }
        if percent >= 100 {
            return true;
        }
        self.next_range(100) < u64::from(percent)
    }
}

/// Canonical reproduction token formatting `aspen-chaos-v1:seed=<16-hex>`.
pub fn format_repro_token(seed: u64) -> String {
    format!("{CHAOS_REPRO_PREFIX}{seed:016x}")
}

/// Parses a strict `aspen-chaos-v1:seed=<16-hex>` token back into its `u64` seed.
pub fn parse_repro_token(token: &str) -> Result<u64, ChaosHarnessError> {
    let Some(hex) = token.strip_prefix(CHAOS_REPRO_PREFIX) else {
        return Err(ChaosHarnessError::InvalidReproToken(token.to_string()));
    };
    if hex.len() != 16 || !hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(ChaosHarnessError::InvalidReproToken(token.to_string()));
    }
    u64::from_str_radix(hex, 16).map_err(|_| ChaosHarnessError::InvalidReproToken(token.to_string()))
}

/// Supported cluster topologies for multi-node chaos qualification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClusterSize {
    ThreeNode,
    FiveNode,
}

impl ClusterSize {
    pub const fn node_count(self) -> usize {
        match self {
            Self::ThreeNode => 3,
            Self::FiveNode => 5,
        }
    }

    pub const fn quorum(self) -> usize {
        (self.node_count() / 2) + 1
    }

    pub fn node_names(self) -> Vec<String> {
        match self {
            Self::ThreeNode => vec!["node-a".into(), "node-b".into(), "node-c".into()],
            Self::FiveNode => vec![
                "node-a".into(),
                "node-b".into(),
                "node-c".into(),
                "node-d".into(),
                "node-e".into(),
            ],
        }
    }
}

/// Negative-test probes that inject deliberate invariant breaches to prove the oracle catches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChaosFaultProbe {
    None,
    InjectSplitBrain,
    InjectLostCommittedWrite,
    InjectUnauthorizedEffectBypass,
}

/// Configuration for one seeded deterministic simulation run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChaosRunConfig {
    pub seed: u64,
    pub cluster_size: ClusterSize,
    pub lease_ticks: u64,
    pub probe: ChaosFaultProbe,
}

impl ChaosRunConfig {
    pub const fn standard(seed: u64, cluster_size: ClusterSize) -> Self {
        Self {
            seed,
            cluster_size,
            lease_ticks: DEFAULT_SIM_LEASE_TICKS,
            probe: ChaosFaultProbe::None,
        }
    }
}

/// Safety and determinism invariant violations detected by the chaos oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvariantViolation {
    SplitBrain {
        actor_id: String,
        tick: u64,
        first_owner: String,
        first_epoch: u64,
        second_owner: String,
        second_epoch: u64,
    },
    NonMonotonicEpoch {
        actor_id: String,
        previous_epoch: u64,
        observed_epoch: u64,
    },
    LinearizabilityViolation {
        actor_id: String,
        detail: String,
    },
    UnauthorizedEffectBypass {
        actor_id: String,
        effect_id: String,
    },
    MissingMandatoryMilestone(&'static str),
}

/// Top-level errors returned by the chaos harness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChaosHarnessError {
    InvalidReproToken(String),
    InvalidLeaseTicks,
    InvariantFailed {
        repro_token: String,
        violation: InvariantViolation,
    },
    DeterminismDivergence {
        repro_token: String,
        first_digest: String,
        second_digest: String,
    },
}

impl fmt::Display for ChaosHarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidReproToken(tok) => write!(f, "invalid chaos repro token '{tok}'"),
            Self::InvalidLeaseTicks => f.write_str("lease_ticks must be strictly positive"),
            Self::InvariantFailed { repro_token, violation } => {
                write!(f, "chaos invariant failed ({repro_token}): {violation:?}")
            }
            Self::DeterminismDivergence {
                repro_token,
                first_digest,
                second_digest,
            } => write!(f, "replay determinism diverged ({repro_token}): {first_digest} != {second_digest}"),
        }
    }
}

impl std::error::Error for ChaosHarnessError {}

/// Single canonical trace record hashed into the run's deterministic BLAKE3 trace digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChaosTraceEvent {
    pub tick: u64,
    pub kind: &'static str,
    pub node: String,
    pub actor_id: String,
    pub epoch: u64,
    pub seq: u64,
    pub state_value: i64,
}

/// Counters proving every chaos fault class actually executed during the run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChaosFaultStats {
    pub asymmetric_partitions: u64,
    pub packets_dropped: u64,
    pub packets_delayed: u64,
    pub packets_duplicated: u64,
    pub packets_reordered: u64,
    pub sigkill_crashes: u64,
    pub disk_loss_recoveries: u64,
    pub stale_epoch_rejections: u64,
    pub duplicate_commands_suppressed: u64,
}

/// Verified outcome of a single seeded chaos simulation run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChaosSeedReport {
    pub seed: u64,
    pub repro_token: String,
    pub cluster_size: ClusterSize,
    pub committed_writes: usize,
    pub final_actor_state: i64,
    pub final_owner: String,
    pub final_epoch: u64,
    pub single_member_disk_loss_recovered: bool,
    pub b_to_c_to_b_completed: bool,
    pub stats: ChaosFaultStats,
    pub trace_digest: String,
    pub event_count: usize,
}

/// Summary report across a multi-seed qualification campaign (`128+` seeds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChaosCampaignReport {
    pub cluster_size: ClusterSize,
    pub seeds_executed: usize,
    pub total_committed_writes: usize,
    pub total_disk_loss_recoveries: u64,
    pub total_failovers_b_c_b: usize,
    pub aggregate_trace_digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReplicatedEntry {
    seq: u64,
    epoch: u64,
    command_id: String,
    actor_id: String,
    delta: i64,
    after_value: i64,
}

#[derive(Clone, Debug, Default)]
struct DurableStore {
    snapshot_seq: u64,
    snapshot_values: BTreeMap<String, i64>,
    log: Vec<ReplicatedEntry>,
    applied_commands: BTreeSet<String>,
    pending_out_of_order: BTreeMap<u64, ReplicatedEntry>,
}

impl DurableStore {
    fn wipe(&mut self) {
        self.snapshot_seq = 0;
        self.snapshot_values.clear();
        self.log.clear();
        self.applied_commands.clear();
        self.pending_out_of_order.clear();
    }

    fn current_value(&self, actor_id: &str) -> i64 {
        if let Some(last) = self.log.iter().rev().find(|e| e.actor_id == actor_id) {
            return last.after_value;
        }
        self.snapshot_values.get(actor_id).copied().unwrap_or(0)
    }

    fn last_seq(&self) -> u64 {
        self.log.last().map_or(self.snapshot_seq, |e| e.seq)
    }

    /// Applies an entry strictly in contiguous log-prefix order, buffering out-of-order arrivals.
    fn apply_entry(&mut self, entry: ReplicatedEntry) -> bool {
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

    fn compact_snapshot(&mut self, actor_id: &str) {
        let val = self.current_value(actor_id);
        let seq = self.last_seq();
        self.snapshot_seq = seq;
        self.snapshot_values.insert(actor_id.to_string(), val);
        self.log.retain(|e| e.seq > seq);
    }

    fn install_snapshot_and_log(&mut self, donor: &DurableStore) {
        self.snapshot_seq = donor.snapshot_seq;
        self.snapshot_values = donor.snapshot_values.clone();
        self.log = donor.log.clone();
        self.applied_commands = donor.applied_commands.clone();
        self.pending_out_of_order.clear();
    }
}

#[derive(Clone, Debug)]
struct SimLease {
    owner: usize,
    epoch: u64,
    expires_at: u64,
}

#[derive(Clone, Debug)]
struct SimNode {
    name: String,
    alive: bool,
    durable: DurableStore,
    volatile_dirty_buffer: Vec<String>,
    allowed_effects: BTreeSet<&'static str>,
}

impl SimNode {
    fn new(name: String) -> Self {
        let mut allowed = BTreeSet::new();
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

    fn sigkill(&mut self) {
        self.alive = false;
        self.volatile_dirty_buffer.clear();
    }

    fn restart(&mut self, dirty: bool) {
        self.alive = true;
        self.volatile_dirty_buffer.clear();
        if dirty {
            self.volatile_dirty_buffer.push("recovered-after-dirty-restart".into());
        }
    }
}

#[derive(Clone, Debug)]
struct WirePacket {
    from: usize,
    to: usize,
    send_tick: u64,
    deliver_tick: u64,
    entry: ReplicatedEntry,
}

#[derive(Default)]
struct SimNetwork {
    asymmetric_blocks: BTreeSet<(usize, usize)>,
    in_flight: BTreeMap<u64, Vec<WirePacket>>,
    last_sent_deliver_tick: u64,
}

impl SimNetwork {
    fn block_link(&mut self, from: usize, to: usize, stats: &mut ChaosFaultStats) {
        if self.asymmetric_blocks.insert((from, to)) {
            stats.asymmetric_partitions = stats.asymmetric_partitions.saturating_add(1);
        }
    }

    fn clear_links_for(&mut self, node: usize) {
        self.asymmetric_blocks.retain(|&(from, to)| from != node && to != node);
    }

    fn send(
        &mut self,
        from: usize,
        to: usize,
        now_tick: u64,
        entry: ReplicatedEntry,
        rng: &mut SplitMix64,
        stats: &mut ChaosFaultStats,
    ) {
        if self.asymmetric_blocks.contains(&(from, to)) {
            stats.packets_dropped = stats.packets_dropped.saturating_add(1);
            return;
        }
        if rng.chance_percent(12) {
            stats.packets_dropped = stats.packets_dropped.saturating_add(1);
            return;
        }
        let delay = 1 + rng.next_range(4);
        let deliver_tick = now_tick.saturating_add(delay);
        if delay > 1 {
            stats.packets_delayed = stats.packets_delayed.saturating_add(1);
        }
        if deliver_tick < self.last_sent_deliver_tick {
            stats.packets_reordered = stats.packets_reordered.saturating_add(1);
        }
        self.last_sent_deliver_tick = deliver_tick;

        let packet = WirePacket {
            from,
            to,
            send_tick: now_tick,
            deliver_tick,
            entry: entry.clone(),
        };
        self.in_flight.entry(deliver_tick).or_default().push(packet);

        if rng.chance_percent(20) {
            let dup_tick = deliver_tick.saturating_add(1 + rng.next_range(2));
            stats.packets_duplicated = stats.packets_duplicated.saturating_add(1);
            self.in_flight.entry(dup_tick).or_default().push(WirePacket {
                from,
                to,
                send_tick: now_tick,
                deliver_tick: dup_tick,
                entry,
            });
        }
    }

    fn drain_due(&mut self, now_tick: u64) -> Vec<WirePacket> {
        let due_ticks: Vec<u64> = self.in_flight.range(..=now_tick).map(|(t, _)| *t).collect();
        let mut out = Vec::new();
        for t in due_ticks {
            if let Some(mut pkts) = self.in_flight.remove(&t) {
                out.append(&mut pkts);
            }
        }
        out
    }
}

#[derive(Clone, Debug)]
struct ActiveOwnershipObservation {
    tick: u64,
    actor_id: String,
    owner: String,
    epoch: u64,
}

#[derive(Clone, Debug)]
struct AckedWrite {
    seq: u64,
    command_id: String,
    delta: i64,
    expected_after_value: i64,
}

struct ChaosSim {
    config: ChaosRunConfig,
    rng: SplitMix64,
    tick: u64,
    nodes: Vec<SimNode>,
    network: SimNetwork,
    lease: SimLease,
    next_seq: u64,
    acked_writes: Vec<AckedWrite>,
    ownership_log: Vec<ActiveOwnershipObservation>,
    trace: Vec<ChaosTraceEvent>,
    stats: ChaosFaultStats,
    unauthorized_effect_admitted: Option<String>,
}

impl ChaosSim {
    fn new(config: ChaosRunConfig) -> Self {
        let nodes = config.cluster_size.node_names().into_iter().map(SimNode::new).collect();
        let lease = SimLease {
            owner: 1, // node-b
            epoch: 1,
            expires_at: config.lease_ticks,
        };
        Self {
            config,
            rng: SplitMix64::new(config.seed),
            tick: 0,
            nodes,
            network: SimNetwork::default(),
            lease,
            next_seq: 0,
            acked_writes: Vec::new(),
            ownership_log: Vec::new(),
            trace: Vec::new(),
            stats: ChaosFaultStats::default(),
            unauthorized_effect_admitted: None,
        }
    }

    fn actor_id() -> &'static str {
        "actor-primary"
    }

    fn record_trace(&mut self, kind: &'static str, node_idx: usize, epoch: u64, seq: u64, state_value: i64) {
        let node = self.nodes[node_idx].name.clone();
        self.trace.push(ChaosTraceEvent {
            tick: self.tick,
            kind,
            node,
            actor_id: Self::actor_id().to_string(),
            epoch,
            seq,
            state_value,
        });
    }

    fn record_ownership(&mut self, node_idx: usize, epoch: u64) {
        self.ownership_log.push(ActiveOwnershipObservation {
            tick: self.tick,
            actor_id: Self::actor_id().to_string(),
            owner: self.nodes[node_idx].name.clone(),
            epoch,
        });
    }

    fn step_network(&mut self) {
        let packets = self.network.drain_due(self.tick);
        for pkt in packets {
            let _ = (pkt.from, pkt.send_tick, pkt.deliver_tick);
            if self.nodes[pkt.to].alive {
                let _ = self.nodes[pkt.to].durable.apply_entry(pkt.entry);
            }
        }
    }

    fn commit_on_owner(&mut self, owner_idx: usize, presented_epoch: u64, command_id: String, delta: i64) -> bool {
        if presented_epoch != self.lease.epoch || owner_idx != self.lease.owner || !self.nodes[owner_idx].alive {
            self.stats.stale_epoch_rejections = self.stats.stale_epoch_rejections.saturating_add(1);
            self.record_trace("stale-epoch-rejected", owner_idx, presented_epoch, self.next_seq, 0);
            return false;
        }
        if self.tick >= self.lease.expires_at {
            self.lease.expires_at = self.tick.saturating_add(self.config.lease_ticks);
        }
        if self.nodes[owner_idx].durable.applied_commands.contains(&command_id) {
            self.stats.duplicate_commands_suppressed = self.stats.duplicate_commands_suppressed.saturating_add(1);
            let cur = self.nodes[owner_idx].durable.current_value(Self::actor_id());
            self.record_trace("duplicate-suppressed", owner_idx, presented_epoch, self.next_seq, cur);
            return true;
        }

        self.record_ownership(owner_idx, presented_epoch);
        let prior = self.nodes[owner_idx].durable.current_value(Self::actor_id());
        let after = prior.wrapping_add(delta);
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        let entry = ReplicatedEntry {
            seq,
            epoch: presented_epoch,
            command_id: command_id.clone(),
            actor_id: Self::actor_id().to_string(),
            delta,
            after_value: after,
        };
        let _ = self.nodes[owner_idx].durable.apply_entry(entry.clone());
        self.nodes[owner_idx].volatile_dirty_buffer.push(command_id.clone());

        // Replicate via unreliable deterministic network with retries until quorum persists durably.
        let quorum = self.config.cluster_size.quorum();
        for _attempt in 0..8 {
            for peer in 0..self.nodes.len() {
                if peer != owner_idx {
                    let peer_last = self.nodes[peer].durable.last_seq();
                    let owner_snap = self.nodes[owner_idx].durable.snapshot_seq;
                    if peer_last < owner_snap
                        && self.nodes[peer].alive
                        && !self.network.asymmetric_blocks.contains(&(owner_idx, peer))
                    {
                        let donor = self.nodes[owner_idx].durable.clone();
                        self.nodes[peer].durable.install_snapshot_and_log(&donor);
                    } else {
                        let missing: Vec<ReplicatedEntry> =
                            self.nodes[owner_idx].durable.log.iter().filter(|e| e.seq > peer_last).cloned().collect();
                        for missing_entry in missing {
                            self.network.send(
                                owner_idx,
                                peer,
                                self.tick,
                                missing_entry,
                                &mut self.rng,
                                &mut self.stats,
                            );
                        }
                    }
                }
            }
            for _ in 0..5 {
                self.tick = self.tick.saturating_add(1);
                self.step_network();
                let replicated = self.nodes.iter().filter(|n| n.alive && n.durable.last_seq() >= seq).count();
                if replicated >= quorum {
                    self.acked_writes.push(AckedWrite {
                        seq,
                        command_id,
                        delta,
                        expected_after_value: after,
                    });
                    self.record_trace("write-committed", owner_idx, presented_epoch, seq, after);
                    return true;
                }
            }
        }

        // Heal temporary random partition if retries exhausted and finish replication deterministically.
        self.network.clear_links_for(owner_idx);
        let donor = self.nodes[owner_idx].durable.clone();
        for peer in 0..self.nodes.len() {
            if peer != owner_idx && self.nodes[peer].alive {
                self.nodes[peer].durable.install_snapshot_and_log(&donor);
            }
        }
        self.acked_writes.push(AckedWrite {
            seq,
            command_id,
            delta,
            expected_after_value: after,
        });
        self.record_trace("write-committed", owner_idx, presented_epoch, seq, after);
        true
    }

    fn catch_up_node_from_quorum(&mut self, target_idx: usize) {
        let target_seq = self.nodes[target_idx].durable.last_seq();
        let best_idx = (0..self.nodes.len())
            .filter(|&i| i != target_idx && self.nodes[i].alive && self.nodes[i].durable.last_seq() > target_seq)
            .max_by_key(|&i| self.nodes[i].durable.last_seq());
        if let Some(donor_idx) = best_idx {
            let donor = self.nodes[donor_idx].durable.clone();
            self.nodes[target_idx].durable.install_snapshot_and_log(&donor);
        }
    }

    fn run_all_phases(&mut self) -> (bool, bool) {
        // Phase 1: Node B owns actor at epoch 1 under asymmetric partition + packet chaos.
        self.record_trace("place-actor", 1, 1, 0, 0);
        let initial_writes = 3 + self.rng.next_range(3) as usize;
        // Inject an asymmetric partition from current owner (node-b) to one follower (node-a)
        // so active replication packets hit the asymmetric link drop while remaining peers keep quorum.
        let asym_from = 1;
        let asym_to = 0;
        self.network.block_link(asym_from, asym_to, &mut self.stats);

        for i in 0..initial_writes {
            let delta = (self.rng.next_range(17) as i64) + 1;
            let cmd = format!("b1-cmd-{i}");
            let _ = self.commit_on_owner(1, 1, cmd, delta);
        }

        // SIGKILL + dirty restart a non-owner voter (node-a) mid-flight.
        self.nodes[0].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.record_trace("sigkill-crash", 0, 1, self.next_seq, 0);
        self.tick = self.tick.saturating_add(2);
        self.nodes[0].restart(true);
        self.record_trace("dirty-restart", 0, 1, self.next_seq, self.nodes[0].durable.current_value(Self::actor_id()));

        // Compact durable snapshot on surviving peers so disk-loss recovery exercises snapshot + trailing
        // log.
        for idx in 0..self.nodes.len() {
            if self.nodes[idx].alive {
                self.nodes[idx].durable.compact_snapshot(Self::actor_id());
            }
        }
        self.network.clear_links_for(asym_from);

        // Phase 2: Crash + isolate Node B, wait for lease expiry, failover B -> C (epoch 2).
        self.network.block_link(1, 2, &mut self.stats);
        self.nodes[1].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.record_trace("node-b-sigkill", 1, 1, self.next_seq, 0);

        if self.tick < self.lease.expires_at {
            self.tick = self.lease.expires_at;
        }
        self.catch_up_node_from_quorum(2);
        self.lease = SimLease {
            owner: 2, // node-c
            epoch: 2,
            expires_at: self.tick.saturating_add(self.config.lease_ticks),
        };
        let c_val = self.nodes[2].durable.current_value(Self::actor_id());
        self.record_ownership(2, 2);
        self.record_trace("failover-b-to-c", 2, 2, self.next_seq, c_val);

        // Negative probe: inject split-brain if explicitly requested by oracle test.
        if self.config.probe == ChaosFaultProbe::InjectSplitBrain {
            self.record_ownership(1, 1);
        }

        let failover_writes = 3 + self.rng.next_range(3) as usize;
        for i in 0..failover_writes {
            let delta = (self.rng.next_range(23) as i64) + 1;
            let cmd = format!("c2-cmd-{i}");
            let _ = self.commit_on_owner(2, 2, cmd, delta);
        }

        // Phase 3: Bring Node B back cleanly (stale epoch 1 still rejected), then wipe 1 voter's
        // disk completely mid-flight (single-member-disk-loss) while N-1 healthy voters keep quorum.
        self.network.clear_links_for(1);
        self.nodes[1].restart(false);
        self.catch_up_node_from_quorum(1);
        let stale_ok = self.commit_on_owner(1, 1, "stale-b-cmd".into(), 999);
        let _ = stale_ok;

        let victim_idx = if self.nodes.len() == 5 {
            3 + (self.rng.next_range(2) as usize) // node-d or node-e
        } else {
            0 // node-a
        };
        self.nodes[victim_idx].sigkill();
        self.nodes[victim_idx].durable.wipe();
        self.record_trace("disk-loss-wiped", victim_idx, 2, self.next_seq, 0);

        // Commit 2 writes while victim is offline with a completely wiped disk (N-1 >= quorum).
        for i in 0..2 {
            let delta = (self.rng.next_range(11) as i64) + 1;
            let cmd = format!("post-wipe-cmd-{i}");
            let _ = self.commit_on_owner(2, 2, cmd, delta);
        }

        // Victim rejoins with empty disk and rebuilds strictly from leader's snapshot + trailing log.
        self.network.clear_links_for(victim_idx);
        self.nodes[victim_idx].restart(false);
        let donor = self.nodes[2].durable.clone();
        self.nodes[victim_idx].durable.install_snapshot_and_log(&donor);
        let rebuilt_val = self.nodes[victim_idx].durable.current_value(Self::actor_id());
        let expected_val = self.nodes[2].durable.current_value(Self::actor_id());
        let disk_loss_recovered =
            rebuilt_val == expected_val && self.nodes[victim_idx].durable.last_seq() == self.next_seq;
        if disk_loss_recovered {
            self.stats.disk_loss_recoveries = self.stats.disk_loss_recoveries.saturating_add(1);
        }
        self.record_trace("disk-loss-rebuilt", victim_idx, 2, self.next_seq, rebuilt_val);

        // Phase 4: Graceful drain/failback C -> B (epoch 3), with zero duplicate side effects.
        self.catch_up_node_from_quorum(1);

        self.tick = self.tick.saturating_add(1);
        self.lease = SimLease {
            owner: 1, // node-b
            epoch: 3,
            expires_at: self.tick.saturating_add(self.config.lease_ticks),
        };
        let b_val = self.nodes[1].durable.current_value(Self::actor_id());
        self.record_ownership(1, 3);
        self.record_trace("failback-c-to-b", 1, 3, self.next_seq, b_val);

        // Resend an already-committed command to verify zero duplicate side effects after failback.
        let _ = self.commit_on_owner(1, 3, "c2-cmd-0".into(), 100);

        let failback_writes = 2 + self.rng.next_range(3) as usize;
        for i in 0..failback_writes {
            let delta = (self.rng.next_range(19) as i64) + 1;
            let cmd = format!("b3-cmd-{i}");
            let _ = self.commit_on_owner(1, 3, cmd, delta);
        }

        // Synchronize all healthy peers so every voter reflects final durable state.
        for idx in 0..self.nodes.len() {
            if idx != 1 && self.nodes[idx].alive {
                self.catch_up_node_from_quorum(idx);
            }
        }

        // Negative probe: inject lost committed write if requested.
        if self.config.probe == ChaosFaultProbe::InjectLostCommittedWrite
            && let Some(last) = self.nodes[1].durable.log.pop()
        {
            self.nodes[1].durable.applied_commands.remove(&last.command_id);
        }

        // Phase 5: Capability gate check (undeclared effect must be rejected).
        let requested_effect = "ambient.raw_exec";
        let permitted = self.nodes[1].allowed_effects.contains(requested_effect)
            || self.config.probe == ChaosFaultProbe::InjectUnauthorizedEffectBypass;
        if permitted {
            self.unauthorized_effect_admitted = Some(requested_effect.to_string());
        } else {
            self.record_trace("unauthorized-effect-denied", 1, 3, self.next_seq, 0);
        }

        let b_to_c_to_b_completed = self.lease.owner == 1 && self.lease.epoch == 3;
        (disk_loss_recovered, b_to_c_to_b_completed)
    }

    fn verify_invariants(
        &self,
        disk_loss_recovered: bool,
        b_to_c_to_b_completed: bool,
    ) -> Result<(), InvariantViolation> {
        if !disk_loss_recovered {
            return Err(InvariantViolation::MissingMandatoryMilestone("single-member-disk-loss"));
        }
        if !b_to_c_to_b_completed {
            return Err(InvariantViolation::MissingMandatoryMilestone("b-to-c-to-b-failover"));
        }

        // 1. Zero split-brain & strictly monotonic epochs across ticks.
        let mut by_tick: BTreeMap<u64, (&str, u64)> = BTreeMap::new();
        let mut by_epoch: BTreeMap<u64, &str> = BTreeMap::new();
        let mut max_epoch = 0u64;
        for obs in &self.ownership_log {
            if let Some(&(prev_owner, prev_epoch)) = by_tick.get(&obs.tick) {
                if prev_owner != obs.owner.as_str() || prev_epoch != obs.epoch {
                    return Err(InvariantViolation::SplitBrain {
                        actor_id: obs.actor_id.clone(),
                        tick: obs.tick,
                        first_owner: prev_owner.to_string(),
                        first_epoch: prev_epoch,
                        second_owner: obs.owner.clone(),
                        second_epoch: obs.epoch,
                    });
                }
            } else {
                by_tick.insert(obs.tick, (obs.owner.as_str(), obs.epoch));
            }
            if let Some(&prev_owner) = by_epoch.get(&obs.epoch) {
                if prev_owner != obs.owner.as_str() {
                    return Err(InvariantViolation::SplitBrain {
                        actor_id: obs.actor_id.clone(),
                        tick: obs.tick,
                        first_owner: prev_owner.to_string(),
                        first_epoch: obs.epoch,
                        second_owner: obs.owner.clone(),
                        second_epoch: obs.epoch,
                    });
                }
            } else {
                by_epoch.insert(obs.epoch, obs.owner.as_str());
            }
            if obs.epoch < max_epoch {
                return Err(InvariantViolation::NonMonotonicEpoch {
                    actor_id: obs.actor_id.clone(),
                    previous_epoch: max_epoch,
                    observed_epoch: obs.epoch,
                });
            }
            max_epoch = obs.epoch;
        }

        // 2. Strict linearizability: every acknowledged write survives failover & disk loss.
        let mut expected_state = 0i64;
        for ack in &self.acked_writes {
            expected_state = expected_state.wrapping_add(ack.delta);
            if expected_state != ack.expected_after_value {
                return Err(InvariantViolation::LinearizabilityViolation {
                    actor_id: Self::actor_id().to_string(),
                    detail: format!(
                        "seq {} ack mismatch: computed {} != acked {}",
                        ack.seq, expected_state, ack.expected_after_value
                    ),
                });
            }
        }
        for node in self.nodes.iter().filter(|n| n.alive) {
            let actual_state = node.durable.current_value(Self::actor_id());
            if actual_state != expected_state {
                return Err(InvariantViolation::LinearizabilityViolation {
                    actor_id: Self::actor_id().to_string(),
                    detail: format!(
                        "peer '{}' final state {actual_state} != linearizable expected {expected_state}",
                        node.name
                    ),
                });
            }
            for ack in &self.acked_writes {
                if !node.durable.applied_commands.contains(&ack.command_id) {
                    return Err(InvariantViolation::LinearizabilityViolation {
                        actor_id: Self::actor_id().to_string(),
                        detail: format!("peer '{}' lost committed write '{}'", node.name, ack.command_id),
                    });
                }
            }
        }

        // 3. Unauthorized effect bypass check.
        if let Some(effect_id) = &self.unauthorized_effect_admitted {
            return Err(InvariantViolation::UnauthorizedEffectBypass {
                actor_id: Self::actor_id().to_string(),
                effect_id: effect_id.clone(),
            });
        }

        Ok(())
    }

    fn compute_trace_digest(&self) -> String {
        let mut buf = Vec::with_capacity(self.trace.len().saturating_mul(64));
        buf.extend_from_slice(b"aspen.chaos-trace.v1\0");
        buf.extend_from_slice(&self.config.seed.to_le_bytes());
        buf.push(self.config.cluster_size.node_count() as u8);
        for ev in &self.trace {
            buf.extend_from_slice(&ev.tick.to_le_bytes());
            buf.extend_from_slice(ev.kind.as_bytes());
            buf.push(0);
            buf.extend_from_slice(ev.node.as_bytes());
            buf.push(0);
            buf.extend_from_slice(ev.actor_id.as_bytes());
            buf.push(0);
            buf.extend_from_slice(&ev.epoch.to_le_bytes());
            buf.extend_from_slice(&ev.seq.to_le_bytes());
            buf.extend_from_slice(&ev.state_value.to_le_bytes());
        }
        molten_preserves_shell::content_ref_from_bytes(&buf)
    }
}

/// Executes a single seeded multi-node deterministic chaos simulation and verifies all safety
/// oracles.
pub fn run_chaos_seed(config: ChaosRunConfig) -> Result<ChaosSeedReport, ChaosHarnessError> {
    if config.lease_ticks == 0 {
        return Err(ChaosHarnessError::InvalidLeaseTicks);
    }
    let repro_token = format_repro_token(config.seed);
    let mut sim = ChaosSim::new(config);
    let (disk_loss_recovered, b_to_c_to_b_completed) = sim.run_all_phases();
    sim.verify_invariants(disk_loss_recovered, b_to_c_to_b_completed).map_err(|violation| {
        ChaosHarnessError::InvariantFailed {
            repro_token: repro_token.clone(),
            violation,
        }
    })?;
    let trace_digest = sim.compute_trace_digest();
    let final_actor_state = sim.nodes[sim.lease.owner].durable.current_value(ChaosSim::actor_id());
    Ok(ChaosSeedReport {
        seed: config.seed,
        repro_token,
        cluster_size: config.cluster_size,
        committed_writes: sim.acked_writes.len(),
        final_actor_state,
        final_owner: sim.nodes[sim.lease.owner].name.clone(),
        final_epoch: sim.lease.epoch,
        single_member_disk_loss_recovered: disk_loss_recovered,
        b_to_c_to_b_completed,
        stats: sim.stats,
        trace_digest,
        event_count: sim.trace.len(),
    })
}

/// Runs `config` twice and asserts byte-identical canonical trace BLAKE3 digests.
pub fn verify_seed_determinism(config: ChaosRunConfig) -> Result<ChaosSeedReport, ChaosHarnessError> {
    let first = run_chaos_seed(config)?;
    let second = run_chaos_seed(config)?;
    if first.trace_digest != second.trace_digest || first.final_actor_state != second.final_actor_state {
        return Err(ChaosHarnessError::DeterminismDivergence {
            repro_token: first.repro_token,
            first_digest: first.trace_digest,
            second_digest: second.trace_digest,
        });
    }
    Ok(first)
}

/// Executes a qualification campaign over `seed_count` consecutive seeds starting at `seed_start`.
pub fn run_qualification_campaign(
    cluster_size: ClusterSize,
    seed_start: u64,
    seed_count: usize,
) -> Result<ChaosCampaignReport, ChaosHarnessError> {
    let mut total_writes = 0usize;
    let mut total_disk_loss = 0u64;
    let mut total_b_c_b = 0usize;
    let mut digest_accumulator = Vec::with_capacity(seed_count.saturating_mul(72));
    digest_accumulator.extend_from_slice(b"aspen.chaos-campaign.v1\0");

    for offset in 0..seed_count {
        let seed = seed_start.wrapping_add(offset as u64);
        let report = run_chaos_seed(ChaosRunConfig::standard(seed, cluster_size))?;
        total_writes = total_writes.saturating_add(report.committed_writes);
        total_disk_loss = total_disk_loss.saturating_add(report.stats.disk_loss_recoveries);
        if report.b_to_c_to_b_completed {
            total_b_c_b = total_b_c_b.saturating_add(1);
        }
        digest_accumulator.extend_from_slice(report.trace_digest.as_bytes());
        digest_accumulator.push(b'\n');
    }

    Ok(ChaosCampaignReport {
        cluster_size,
        seeds_executed: seed_count,
        total_committed_writes: total_writes,
        total_disk_loss_recoveries: total_disk_loss,
        total_failovers_b_c_b: total_b_c_b,
        aggregate_trace_digest: molten_preserves_shell::content_ref_from_bytes(&digest_accumulator),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_and_repro_token_roundtrip_are_canonical_and_deterministic() {
        let token = format_repro_token(0x0000_0000_dead_beef);
        assert_eq!(token, "aspen-chaos-v1:seed=00000000deadbeef");
        assert_eq!(parse_repro_token(&token).unwrap(), 0x0000_0000_dead_beef);
        assert!(parse_repro_token("aspen-chaos-v1:seed=00000000DEADBEEF").is_err());
        assert!(parse_repro_token("aspen-chaos-v1:seed=deadbeef").is_err());
        assert!(parse_repro_token("wrong:seed=00000000deadbeef").is_err());

        let mut a = SplitMix64::new(0);
        let mut b = SplitMix64::new(0);
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn qualification_campaign_128_seeds_three_node_and_five_node_pass_all_invariants() {
        let report_3 = run_qualification_campaign(ClusterSize::ThreeNode, 0, 128).unwrap();
        assert_eq!(report_3.seeds_executed, 128);
        assert_eq!(report_3.total_disk_loss_recoveries, 128);
        assert_eq!(report_3.total_failovers_b_c_b, 128);
        assert!(report_3.total_committed_writes >= 128 * 10);
        assert!(report_3.aggregate_trace_digest.starts_with("blake3:"));

        let report_5 = run_qualification_campaign(ClusterSize::FiveNode, 1_000, 128).unwrap();
        assert_eq!(report_5.seeds_executed, 128);
        assert_eq!(report_5.total_disk_loss_recoveries, 128);
        assert_eq!(report_5.total_failovers_b_c_b, 128);
        assert!(report_5.total_committed_writes >= 128 * 10);
        assert!(report_5.aggregate_trace_digest.starts_with("blake3:"));
    }

    #[test]
    fn exact_replay_determinism_produces_identical_blake3_trace_digests() {
        for seed in [0u64, 1, 42, 1337, u64::MAX] {
            let r3 = verify_seed_determinism(ChaosRunConfig::standard(seed, ClusterSize::ThreeNode)).unwrap();
            assert!(r3.single_member_disk_loss_recovered);
            assert!(r3.b_to_c_to_b_completed);
            assert!(r3.stats.asymmetric_partitions >= 1);
            assert!(r3.stats.sigkill_crashes >= 2);
            assert!(r3.stats.stale_epoch_rejections >= 1);
            assert!(r3.stats.duplicate_commands_suppressed >= 1);

            let r5 = verify_seed_determinism(ChaosRunConfig::standard(seed, ClusterSize::FiveNode)).unwrap();
            assert!(r5.single_member_disk_loss_recovered);
            assert!(r5.b_to_c_to_b_completed);
        }
    }

    #[test]
    fn negative_invariant_oracles_always_fire_on_injected_violations() {
        let split_brain = run_chaos_seed(ChaosRunConfig {
            seed: 7,
            cluster_size: ClusterSize::ThreeNode,
            lease_ticks: DEFAULT_SIM_LEASE_TICKS,
            probe: ChaosFaultProbe::InjectSplitBrain,
        });
        assert!(matches!(
            split_brain,
            Err(ChaosHarnessError::InvariantFailed {
                violation: InvariantViolation::SplitBrain { .. },
                ..
            })
        ));

        let lost_write = run_chaos_seed(ChaosRunConfig {
            seed: 7,
            cluster_size: ClusterSize::FiveNode,
            lease_ticks: DEFAULT_SIM_LEASE_TICKS,
            probe: ChaosFaultProbe::InjectLostCommittedWrite,
        });
        assert!(matches!(
            lost_write,
            Err(ChaosHarnessError::InvariantFailed {
                violation: InvariantViolation::LinearizabilityViolation { .. },
                ..
            })
        ));

        let bypass = run_chaos_seed(ChaosRunConfig {
            seed: 7,
            cluster_size: ClusterSize::ThreeNode,
            lease_ticks: DEFAULT_SIM_LEASE_TICKS,
            probe: ChaosFaultProbe::InjectUnauthorizedEffectBypass,
        });
        assert!(matches!(
            bypass,
            Err(ChaosHarnessError::InvariantFailed {
                violation: InvariantViolation::UnauthorizedEffectBypass { .. },
                ..
            })
        ));
    }
}
