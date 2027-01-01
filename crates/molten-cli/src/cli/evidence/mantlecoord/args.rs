//! CLI argument definitions, output payloads, and constants for `molten mantle-coord`.

pub(super) const MANTLE_COORD_DIR: &str = "mantle-coord";
pub(super) const LEASES_SUBDIR: &str = "leases";
pub(super) const GC_FENCES_SUBDIR: &str = "gc-fences";
pub(super) const GC_RECEIPTS_SUBDIR: &str = "gc-receipts";
pub(super) const REPLAYS_SUBDIR: &str = "replays";
pub(super) const COORD_LOCK_FILE: &str = ".coord.lock";
pub(crate) const HOST_GC_FENCE_SCHEMA: &str = "aspen.mantle.gc-host-fence.v1";
pub(super) const DEFAULT_STORE_DIR: &str = "/nix/store";
pub(super) const MAX_DIR_ENTRIES: usize = 65_536;
pub(super) const DEFAULT_REPLAY_NON_CLAIM: &str =
    "index entry records bundle digest and iroh blob ticket only; remote blob availability is not verified";

#[derive(Debug, clap::Args)]
pub(crate) struct LeasePinArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) lease_id: String,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long = "path", required = true)]
    pub(crate) paths: Vec<String>,
    #[arg(long)]
    pub(crate) now_ms: u64,
    #[arg(long)]
    pub(crate) ttl_ms: u64,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct GcPlanCheckArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) plan_digest: String,
    #[arg(long = "evict")]
    pub(crate) evict_paths: Vec<String>,
    #[arg(long)]
    pub(crate) now_ms: u64,
    #[arg(long, default_value = DEFAULT_STORE_DIR)]
    pub(crate) store_dir: String,
    #[arg(long = "protected")]
    pub(crate) protected_paths: Vec<String>,
    #[arg(long = "candidate-root")]
    pub(crate) candidate_roots: Vec<String>,
    #[arg(long)]
    pub(crate) override_reason: Option<String>,
    #[arg(long = "non-claim")]
    pub(crate) non_claims: Vec<String>,
    /// Optional explicit generation fence submitted by the caller; if lower than the host's
    /// persisted monotonic fence, evaluation fails closed as a stale fence.
    #[arg(long)]
    pub(crate) generation_fence: Option<u64>,
    #[arg(long)]
    pub(crate) claim: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ReplayRecordArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) replay_id: String,
    #[arg(long)]
    pub(crate) schema: String,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) repo: String,
    #[arg(long)]
    pub(crate) rev: String,
    #[arg(long)]
    pub(crate) target: String,
    #[arg(long)]
    pub(crate) bundle_blake3: String,
    #[arg(long)]
    pub(crate) ticket: String,
    #[arg(long)]
    pub(crate) now_ms: u64,
    #[arg(long = "non-claim")]
    pub(crate) non_claims: Vec<String>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ReplayListArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) repo: Option<String>,
    #[arg(long)]
    pub(crate) host: Option<String>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum MantleCoordCommand {
    LeasePin(LeasePinArgs),
    GcPlanCheck(GcPlanCheckArgs),
    ReplayRecord(ReplayRecordArgs),
    ReplayList(ReplayListArgs),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostGcFenceState {
    pub(crate) schema: String,
    pub(crate) host: String,
    pub(crate) generation_fence: u64,
    pub(crate) last_plan_digest_blake3: String,
    pub(crate) last_decision_digest_blake3: String,
    pub(crate) updated_at_ms: u64,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct LeasePinOutput {
    pub(super) envelope_encoding: &'static str,
    pub(super) envelope_digest_blake3: String,
    pub(super) path: String,
    pub(super) lease: molten::mantle_coord::MantleGcLease,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct GcPlanCheckOutput {
    pub(super) envelope_encoding: &'static str,
    pub(super) envelope_digest_blake3: String,
    pub(super) claimed: bool,
    pub(super) fence_path: Option<String>,
    pub(super) receipt_path: Option<String>,
    pub(super) result: molten::mantle_coord::GcSafetyDecision,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct ReplayRecordOutput {
    pub(super) envelope_encoding: &'static str,
    pub(super) envelope_digest_blake3: String,
    pub(super) path: String,
    pub(super) record_digest_blake3: String,
    pub(super) record: molten::mantle_coord::FlakeReplayRecord,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct ReplayListOutput {
    pub(super) envelope_encoding: &'static str,
    pub(super) envelope_digest_blake3: String,
    pub(super) schema: String,
    pub(super) count: usize,
    pub(super) index_digest_blake3: String,
    pub(super) records: Vec<molten::mantle_coord::FlakeReplayRecord>,
}
