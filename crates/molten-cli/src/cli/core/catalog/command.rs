#[derive(Debug, clap::Args)]
pub(crate) struct SearchArgs {
    #[arg(long)]
    pub(crate) registry: std::path::PathBuf,
    #[arg(long)]
    pub(crate) ledger: Option<std::path::PathBuf>,
    #[arg(long = "kind")]
    pub(crate) artifact_kind: Option<String>,
    #[arg(long = "ledger-kind")]
    pub(crate) ledger_kind: Option<String>,
    #[arg(long = "schema-ref")]
    pub(crate) schema_ref: Option<String>,
    #[arg(long = "structural-fingerprint")]
    pub(crate) structural_fingerprint: Option<String>,
    #[arg(long = "effect-ref")]
    pub(crate) effect_ref: Option<String>,
    #[arg(long = "policy-ref")]
    pub(crate) policy_ref: Option<String>,
    #[arg(long = "capability-ref")]
    pub(crate) capability_ref: Option<String>,
    #[arg(long = "evidence-ref")]
    pub(crate) evidence_ref: Option<String>,
    #[arg(long = "dependency-ref")]
    pub(crate) dependency_ref: Option<String>,
    #[arg(long = "dependent-ref")]
    pub(crate) dependent_ref: Option<String>,
    #[arg(long = "receipt-operation")]
    pub(crate) receipt_operation: Option<String>,
    #[arg(long = "receipt-decision")]
    pub(crate) receipt_decision: Option<String>,
    #[arg(long = "transcript-status")]
    pub(crate) transcript_status: Option<String>,
    #[arg(long = "upgrade-status")]
    pub(crate) upgrade_status: Option<String>,
    #[arg(long)]
    pub(crate) text: Option<String>,
    #[arg(long = "root")]
    pub(crate) root_refs: Vec<String>,
    #[arg(long = "include-dependencies", default_value = "true")]
    pub(crate) dependency_inclusion_enabled: bool,
    #[arg(long = "include-dependents", default_value = "true")]
    pub(crate) dependent_inclusion_enabled: bool,
    #[arg(long = "hide-ref")]
    pub(crate) hidden_refs: Vec<String>,
    #[arg(long)]
    pub(crate) receipt_out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    List {
        #[arg(long)]
        registry: std::path::PathBuf,
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long = "hide-ref")]
        hidden_refs: Vec<String>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    View {
        reference: String,
        #[arg(long)]
        registry: std::path::PathBuf,
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        #[arg(long = "payload")]
        payload_inclusion_enabled: bool,
        #[arg(long = "redacted", default_value = "true")]
        redaction_enabled: bool,
        #[arg(long = "hide-ref")]
        hidden_refs: Vec<String>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    Search(Box<SearchArgs>),
    Deps {
        reference: String,
        #[arg(long)]
        registry: std::path::PathBuf,
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        #[arg(long)]
        transitive: bool,
        #[arg(long = "hide-ref")]
        hidden_refs: Vec<String>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    Dependents {
        reference: String,
        #[arg(long)]
        registry: std::path::PathBuf,
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        #[arg(long)]
        transitive: bool,
        #[arg(long = "hide-ref")]
        hidden_refs: Vec<String>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    ShortId {
        prefix: String,
        #[arg(long)]
        registry: std::path::PathBuf,
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        #[arg(id = "min_length", long = "min-length", default_value_t = molten::inventory::DEFAULT_SHORT_ID_MIN_LENGTH)]
        min_chars: usize,
        #[arg(long = "hide-ref")]
        hidden_refs: Vec<String>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    Chunks {
        #[arg(long)]
        chunks: std::path::PathBuf,
        #[arg(long = "hide-ref")]
        hidden_refs: Vec<String>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    McpCall {
        request: std::path::PathBuf,
        #[arg(long)]
        registry: std::path::PathBuf,
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        #[arg(long)]
        chunks: Option<std::path::PathBuf>,
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        #[arg(long)]
        receipt_out: Option<std::path::PathBuf>,
    },
    Show {
        artifact: std::path::PathBuf,
    },
}
