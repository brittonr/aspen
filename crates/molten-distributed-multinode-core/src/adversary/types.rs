//! Public PRNG, repro-token, topology, configuration, and report types for [`super`].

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
        self.next_u64().checked_rem(upper_exclusive).unwrap_or_default()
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
pub fn parse_repro_token(token: &str) -> Result<u64, super::fault::ChaosHarnessError> {
    let Some(hex) = token.strip_prefix(CHAOS_REPRO_PREFIX) else {
        return Err(super::fault::ChaosHarnessError::InvalidReproToken(token.to_string()));
    };
    if hex.len() != 16 || !hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(super::fault::ChaosHarnessError::InvalidReproToken(token.to_string()));
    }
    u64::from_str_radix(hex, 16).map_err(|_| super::fault::ChaosHarnessError::InvalidReproToken(token.to_string()))
}

/// Supported cluster topologies for multi-node chaos qualification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ClusterSize {
    ThreeNode,
    FiveNode,
}

impl ClusterSize {
    pub const fn node_count(self) -> u32 {
        match self {
            Self::ThreeNode => 3,
            Self::FiveNode => 5,
        }
    }

    pub const fn quorum(self) -> u32 {
        (self.node_count() / 2).saturating_add(1)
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

/// Target host architecture for heterogeneous multi-node chaos qualification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum SimNodeArch {
    X86_64Linux,
    Aarch64Linux,
    Aarch64Darwin,
}

impl SimNodeArch {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X86_64Linux => "x86_64-linux",
            Self::Aarch64Linux => "aarch64-linux",
            Self::Aarch64Darwin => "aarch64-darwin",
        }
    }
}

/// Canonical 5-node heterogeneous fleet layout (`4x x86_64-linux + 1x aarch64-linux`).
pub const HETEROGENEOUS_FLEET_5: [(&str, SimNodeArch); 5] = [
    ("britton-desktop", SimNodeArch::X86_64Linux),
    ("aspen1", SimNodeArch::X86_64Linux),
    ("aspen2", SimNodeArch::X86_64Linux),
    ("aspen3", SimNodeArch::X86_64Linux),
    ("britton-mac-pro", SimNodeArch::Aarch64Linux),
];

/// Negative-test probes that inject deliberate invariant breaches to prove the oracle catches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChaosFaultProbe {
    None,
    InjectSplitBrain,
    InjectLostCommittedWrite,
    InjectUnauthorizedEffectBypass,
    InjectSnapshotCorruption,
    InjectCrossIsaDoubleExecution,
}

/// Consecutive seed range for a qualification campaign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedRange {
    pub seed_start: u64,
    pub seed_count: u64,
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

pub use self::outcomes::*;

mod outcomes {
    use super::*;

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
        pub seeds_executed: u64,
        pub total_committed_writes: usize,
        pub total_disk_loss_recoveries: u64,
        pub total_failovers_b_c_b: usize,
        pub aggregate_trace_digest: String,
    }

    /// Configuration for one seeded heterogeneous 5-node cross-ISA migration chaos run.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct CrossIsaFleetConfig {
        pub seed: u64,
        pub lease_ticks: u64,
        pub probe: ChaosFaultProbe,
    }

    impl CrossIsaFleetConfig {
        pub const fn standard(seed: u64) -> Self {
            Self {
                seed,
                lease_ticks: DEFAULT_SIM_LEASE_TICKS,
                probe: ChaosFaultProbe::None,
            }
        }
    }

    /// Verified record of one portable cross-ISA migration hop during a chaos simulation.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CrossIsaMigrationHop {
        pub from_node: String,
        pub from_arch: SimNodeArch,
        pub to_node: String,
        pub to_arch: SimNodeArch,
        pub new_epoch: u64,
        pub committed_seq: u64,
        pub snapshot_digest: String,
    }

    /// Verified outcome of a single seeded heterogeneous 5-node cross-ISA migration chaos run.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CrossIsaSeedReport {
        pub seed: u64,
        pub repro_token: String,
        pub committed_writes: usize,
        pub final_actor_state: i64,
        pub final_owner: String,
        pub final_owner_arch: SimNodeArch,
        pub final_epoch: u64,
        pub x86_to_arm_to_x86_completed: bool,
        pub single_member_disk_loss_recovered: bool,
        pub migrations: Vec<CrossIsaMigrationHop>,
        pub stats: ChaosFaultStats,
        pub trace_digest: String,
        pub event_count: usize,
    }

    /// Summary report across a heterogeneous 5-node cross-ISA qualification campaign (`256+`
    /// seeds).
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CrossIsaCampaignReport {
        pub seeds_executed: u64,
        pub total_committed_writes: usize,
        pub total_cross_isa_migrations: usize,
        pub total_disk_loss_recoveries: u64,
        pub total_duplicate_commands_suppressed: u64,
        pub total_stale_epoch_rejections: u64,
        pub aggregate_trace_digest: String,
    }
}
