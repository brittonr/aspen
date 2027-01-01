//! CLI argument definitions, output payloads, and path constants for `molten rising-tide`.

pub(super) const DEFAULT_SIGNING_KEY_FILE: &str = "source-trust-signing.key";
pub(super) const RISING_TIDE_DIR: &str = "rising-tide";
pub(super) const RECEIPTS_SUBDIR: &str = "receipts";
pub(super) const SCHEDULES_SUBDIR: &str = "schedules";
pub(super) const CLAIM_LOCK_FILE: &str = ".claim.lock";
pub(super) const DEFAULT_TTL_SECS: u64 = 86_400;
pub(super) const MAX_SIGNING_KEY_BYTES: u64 = 256;
pub(super) const MAX_JSON_FILE_BYTES: u64 = 1_048_576;

#[derive(Debug, clap::Args)]
pub(crate) struct EmitArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) repo: String,
    #[arg(long)]
    pub(crate) git_rev: String,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) arch: String,
    #[arg(long)]
    pub(crate) generation_blake3: String,
    #[arg(long)]
    pub(crate) provenance: molten::rising_tide::RisingTideProvenanceClass,
    #[arg(long)]
    pub(crate) status: molten::rising_tide::RisingTideStatus,
    #[arg(long = "non-claim", required = true)]
    pub(crate) non_claims: Vec<String>,
    #[arg(long)]
    pub(crate) profile: Option<String>,
    #[arg(long)]
    pub(crate) replay_digest: Option<String>,
    #[arg(long)]
    pub(crate) guest_closure: Option<String>,
    #[arg(long, default_value_t = DEFAULT_TTL_SECS)]
    pub(crate) ttl_secs: u64,
    #[arg(long, default_value_t = 0)]
    pub(crate) logical_tick: u64,
    #[arg(long)]
    pub(crate) recorded_at_unix: Option<u64>,
    #[arg(long)]
    pub(crate) signing_key: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ScheduleSetArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) schedule_id: String,
    #[arg(long)]
    pub(crate) profile: String,
    #[arg(long)]
    pub(crate) interval_secs: u64,
    #[arg(long)]
    pub(crate) require_verify_kvm: bool,
    #[arg(long)]
    pub(crate) require_arch: Option<String>,
    #[arg(long)]
    pub(crate) next_due_unix: Option<u64>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ScheduleDueArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) arch: String,
    #[arg(long)]
    pub(crate) verify_kvm: bool,
    #[arg(long)]
    pub(crate) dev_kvm_present: bool,
    #[arg(long)]
    pub(crate) lan_ip: Option<String>,
    #[arg(long)]
    pub(crate) generation_blake3: Option<String>,
    #[arg(long)]
    pub(crate) now_unix: Option<u64>,
    #[arg(long)]
    pub(crate) claim: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct MatrixArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long = "expected-rev")]
    pub(crate) expected_revs: Vec<String>,
    #[arg(long = "expected-gen")]
    pub(crate) expected_gens: Vec<String>,
    #[arg(long = "trusted-pubkey")]
    pub(crate) trusted_pubkeys: Vec<String>,
    #[arg(long)]
    pub(crate) now_unix: Option<u64>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct PromoteCheckArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) candidate_gen: String,
    #[arg(long = "require", required = true)]
    pub(crate) required_classes: Vec<molten::rising_tide::RisingTideProvenanceClass>,
    #[arg(long = "expected-rev")]
    pub(crate) expected_revs: Vec<String>,
    #[arg(long = "trusted-pubkey")]
    pub(crate) trusted_pubkeys: Vec<String>,
    #[arg(long)]
    pub(crate) break_glass: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) now_unix: Option<u64>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum RisingTideCommand {
    Emit(Box<EmitArgs>),
    ScheduleSet(ScheduleSetArgs),
    ScheduleDue(ScheduleDueArgs),
    Matrix(MatrixArgs),
    PromoteCheck(PromoteCheckArgs),
}

#[derive(Debug, serde::Serialize)]
pub(super) struct EmitOutput {
    pub(super) receipt_blake3: String,
    pub(super) envelope_encoding: &'static str,
    pub(super) envelope_digest_blake3: String,
    pub(super) path: String,
    pub(super) receipt: molten::rising_tide::RisingTideReceipt,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct ScheduleSetOutput {
    pub(super) path: String,
    pub(super) schedule: molten::rising_tide::RisingTideSchedule,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct ScheduleDueOutput {
    pub(super) claimed: bool,
    pub(super) evaluation: molten::rising_tide::ScheduleEvaluation,
}
