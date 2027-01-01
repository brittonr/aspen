#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    LocalNode {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        release_gate_out: Option<std::path::PathBuf>,
        #[arg(long)]
        replay_verify_out: Option<std::path::PathBuf>,
        #[arg(long)]
        replay_index_out: Option<std::path::PathBuf>,
    },
    NixReleaseExport {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    NixReleaseVerify {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        evidence: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
    ReleaseBundleExport {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    ReleaseBundleVerify {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        bundle: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
        #[arg(long = "signed-member")]
        signed_members: Vec<std::path::PathBuf>,
        #[arg(long)]
        require_signed_members: bool,
        #[arg(long, default_value = "release-evidence")]
        signed_purpose: String,
        #[arg(long, default_value = "local-release-trust-root")]
        signed_trust_root: String,
        #[arg(long, default_value = "local-release-key")]
        signed_key: String,
        #[arg(long)]
        signed_key_ledger: Option<std::path::PathBuf>,
        #[arg(long)]
        signed_key_ref: Option<String>,
        #[arg(long)]
        signed_key_id: Option<String>,
        #[arg(long)]
        signed_signer: Option<String>,
    },
    ReleasePromote {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        bundle_verify: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
        #[arg(long)]
        signed_key_ledger: std::path::PathBuf,
        #[arg(long, default_value = "local-release-trust-root")]
        signed_trust_root: String,
        #[arg(long)]
        signed_key_ref: Option<String>,
        #[arg(long)]
        signed_key_id: Option<String>,
        #[arg(long)]
        signed_signer: Option<String>,
        #[arg(long)]
        source_evidence: String,
        /// Text Preserves Octet gate receipt (`molten test octet gate --receipt-out`) for this
        /// candidate.
        #[arg(long)]
        octet_gate_receipt: std::path::PathBuf,
        /// The `object-corpus-receipt.json` the gate receipt binds; its sources are re-read from
        /// this candidate to recompute the receipt's source fingerprint.
        #[arg(long)]
        octet_object_corpus: std::path::PathBuf,
        /// `release-cairn-validation-v1` binding written by `molten dogfood cairn-validate` in this
        /// candidate's source root.
        #[arg(long)]
        cairn_validation_receipt: std::path::PathBuf,
    },
    /// Run `cairn validate --root . --policy POLICY --strict` in this source root and bind its
    /// receipt to the policy and to a digest of every validated document.
    CairnValidate {
        /// The Cairn executable.
        #[arg(long)]
        cairn: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    ReleasePromotionSummary {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        signed_key_ledger: Option<std::path::PathBuf>,
        #[arg(long, default_value = "local-release-trust-root")]
        signed_trust_root: String,
        #[arg(long)]
        signed_key_ref: Option<String>,
        #[arg(long)]
        signed_key_id: Option<String>,
        #[arg(long)]
        signed_signer: Option<String>,
    },
    ReleaseExport {
        #[arg(long)]
        output_path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        manifest_out: std::path::PathBuf,
    },
    ReleaseExportVerify {
        #[arg(long)]
        bundle: std::path::PathBuf,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
    Show {
        artifact: std::path::PathBuf,
    },
    /// Exit non-zero unless the canonical receipt itself records the expected decision.
    VerifyDecision {
        artifact: std::path::PathBuf,
        #[arg(long, default_value = "pass")]
        expect: String,
    },
}
