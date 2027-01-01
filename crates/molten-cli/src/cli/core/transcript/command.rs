type FilePath = std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub(crate) struct ParseArgs {
    pub(crate) markdown: FilePath,
    #[arg(long)]
    pub(crate) out: FilePath,
    #[arg(long = "dependency")]
    pub(crate) dependency_refs: Vec<String>,
    #[arg(long = "dependency-closure-hash")]
    pub(crate) dependency_closure_hash: Option<String>,
    #[arg(long = "artifact-ref")]
    pub(crate) artifact_refs: Vec<String>,
    #[arg(long = "schema-ref")]
    pub(crate) schema_refs: Vec<String>,
    #[arg(long = "handler-profile-ref")]
    pub(crate) handler_profile_ref: Option<String>,
    #[arg(long = "policy-ref")]
    pub(crate) policy_refs: Vec<String>,
    #[arg(long = "capability-ref")]
    pub(crate) capability_refs: Vec<String>,
    #[arg(long = "resource-ref")]
    pub(crate) resource_refs: Vec<String>,
    #[arg(long = "effect-ref")]
    pub(crate) effect_manifest_refs: Vec<String>,
    #[arg(long = "revocation-ref")]
    pub(crate) revocation_refs: Vec<String>,
    #[arg(long = "seed-ref")]
    pub(crate) seed_ref: Option<String>,
    #[arg(long = "logical-time")]
    pub(crate) logical_time: Option<u64>,
    #[arg(long = "expected-ref")]
    pub(crate) expected_refs: Vec<String>,
    #[arg(long = "resolution-ref")]
    pub(crate) resolution_refs: Vec<String>,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Top {
    Parse(Box<ParseArgs>),
    Run {
        transcript: FilePath,
        #[arg(long)]
        cache: Option<FilePath>,
        #[arg(long, default_value = "fresh")]
        state: String,
        #[arg(long)]
        save_root: Option<FilePath>,
        #[arg(long)]
        out: Option<FilePath>,
        #[arg(long)]
        receipt_out: Option<FilePath>,
        #[arg(long)]
        failure_out: Option<FilePath>,
    },
    Show {
        transcript: FilePath,
    },
    Render {
        transcript: FilePath,
        #[arg(long)]
        receipt: Option<FilePath>,
        #[arg(long)]
        out: FilePath,
    },
}
