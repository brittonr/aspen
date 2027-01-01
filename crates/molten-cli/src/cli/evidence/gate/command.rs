type FilePath = std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseProfileArgs {
    #[arg(long)]
    pub(crate) profile_id: String,
    #[arg(long)]
    pub(crate) tier: String,
    #[arg(long)]
    pub(crate) candidate_ref: Option<String>,
    #[arg(long)]
    pub(crate) source_gate_ref: Option<String>,
    #[arg(long)]
    pub(crate) policy_ref: Option<String>,
    #[arg(long)]
    pub(crate) octet_ref: Option<String>,
    #[arg(long)]
    pub(crate) cairn_ref: Option<String>,
    #[arg(long)]
    pub(crate) stack_provenance_ref: Option<String>,
    #[arg(long)]
    pub(crate) production_profile_ref: Option<String>,
    #[arg(long)]
    pub(crate) expected_generated_export_ref: Option<String>,
    #[arg(long)]
    pub(crate) actual_generated_export_ref: Option<String>,
    #[arg(long)]
    pub(crate) stack_provenance_required: bool,
    #[arg(long = "accepted-valence-policy-hash")]
    pub(crate) accepted_valence_policy_hashes: Vec<String>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<FilePath>,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    Check {
        artifact: FilePath,
        #[arg(long)]
        failure_out: Option<FilePath>,
        #[arg(long)]
        receipt_out: Option<FilePath>,
    },
    ReleaseProfile(Box<ReleaseProfileArgs>),
}
