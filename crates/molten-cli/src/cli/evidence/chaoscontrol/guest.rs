//! Thin shell for ChaosControl guest-execution bundles: read bounded inputs from two capability
//! roots, run the pure admission, and store the receipt only after it is admitted.

use preserves::ValueImpl as _;

/// Inputs supplied apart from the bundle live under `--source-root`; the signed bundle directory
/// written by `guest-execution-bundle export` is `--bundle-root`.
#[derive(Debug, clap::Args)]
pub(crate) struct ImportArguments {
    #[arg(long)]
    source_root: std::path::PathBuf,
    /// Independently supplied `molten.chaoscontrol-expected-guest-execution.v1` policy.
    #[arg(long)]
    expected: String,
    /// The measured closure's `manifest.json`, `manifest.sig` and `signing-key.pub`.
    #[arg(long)]
    closure_manifest: String,
    #[arg(long)]
    closure_signature: String,
    #[arg(long)]
    closure_public_key: String,
    /// The campaign's disposable experimental trust record and its signature.
    #[arg(long)]
    trust: String,
    #[arg(long)]
    trust_signature: String,
    /// The producer replay verdict, for a snapshot-backed replay bundle only.
    #[arg(long)]
    replay_verdict: Option<String>,
    #[arg(long)]
    bundle_root: std::path::PathBuf,
    #[arg(long)]
    ledger: std::path::PathBuf,
}

fn open(root: &std::path::Path) -> super::Outcome<cap_std::fs::Dir> {
    cap_std::fs::Dir::open_ambient_dir(root, cap_std::ambient_authority()).map_err(molten::failures::Failure::from)
}

fn text(bytes: Vec<u8>) -> super::Outcome<String> {
    String::from_utf8(bytes).map_err(|_| {
        super::denied(molten::fabric_consistency::chaoscontrol::conformance::guestbundle::ImportIssue::Decode)
    })
}

fn leaf(root: &cap_std::fs::Dir, member: &str) -> super::Outcome<String> {
    text(super::read_member(
        root,
        member,
        molten::fabric_consistency::chaoscontrol::conformance::guestbundle::MAX_GUEST_MEMBER_BYTES,
    )?)
}

fn relative(root: &cap_std::fs::Dir, member: &str) -> super::Outcome<String> {
    let path = molten::node_state::RelativePath::parse(member)?;
    text(super::read_relative(
        root,
        &path,
        molten::fabric_consistency::chaoscontrol::conformance::guestbundle::MAX_GUEST_MEMBER_BYTES,
    )?)
}

fn inputs(
    arguments: &ImportArguments,
) -> super::Outcome<molten::fabric_consistency::chaoscontrol::conformance::guestbundle::GuestInputs> {
    let source = open(&arguments.source_root)?;
    let bundle_root = open(&arguments.bundle_root)?;
    let bundle = relative(&bundle_root, "bundle.json")?;
    let members = molten::fabric_consistency::chaoscontrol::conformance::guestbundle::interpreted_locations(&bundle)
        .map_err(super::denied)?
        .into_iter()
        .map(|(role, location)| relative(&bundle_root, &location).map(|member| (role, member)))
        .collect::<super::Outcome<std::collections::BTreeMap<_, _>>>()?;
    Ok(molten::fabric_consistency::chaoscontrol::conformance::guestbundle::GuestInputs {
        expected: leaf(&source, &arguments.expected)?,
        closure_manifest: leaf(&source, &arguments.closure_manifest)?,
        closure_signature: leaf(&source, &arguments.closure_signature)?,
        closure_public_key: leaf(&source, &arguments.closure_public_key)?,
        trust: leaf(&source, &arguments.trust)?,
        trust_signature: leaf(&source, &arguments.trust_signature)?,
        bundle_signature: relative(&bundle_root, "bundle.json.sig")?,
        sources: relative(
            &bundle_root,
            molten::fabric_consistency::chaoscontrol::conformance::guestbundle::SOURCES_MEMBER,
        )?,
        bundle,
        members,
        replay_verdict: arguments.replay_verdict.as_deref().map(|member| leaf(&source, member)).transpose()?,
    })
}

// r[impl molten.testing.chaoscontrol_smr_evidence]
// r[impl molten.testing.chaoscontrol_smr_boundary]
pub(super) fn import(arguments: &ImportArguments) -> super::Outcome<()> {
    let imported = molten::fabric_consistency::chaoscontrol::conformance::guestbundle::import(&inputs(arguments)?)
        .map_err(super::denied)?;
    // Denied evidence cannot create or mutate a destination ledger.
    let root = molten::journal::open_capability_ledger_root(&arguments.ledger)?;
    let stored = molten::journal::import_artifact_with_root(&root, &imported.value)?;
    if stored.artifact_ref != imported.receipt_ref {
        return Err(molten::failures::Failure::invalid_harness("ChaosControl receipt identity changed during storage"));
    }
    println!(
        "chaoscontrol status={} evidence-class=guest-execution receipt={} execution={} replay={} authority=false",
        imported.status, imported.receipt_ref, imported.execution_ref, imported.replay_class
    );
    Ok(())
}

/// `None` when the stored value is not a guest-execution receipt.
pub(super) fn status(value: &preserves::IOValue, receipt_ref: &str) -> Option<super::Outcome<()>> {
    let fields = value.collect_simple_record(
        molten::fabric_consistency::chaoscontrol::conformance::guestbundle::GUEST_RECEIPT_RECORD_LABEL,
        Some(2),
    )?;
    Some(revalidate(value, &fields[0], receipt_ref))
}

fn revalidate(
    value: &preserves::IOValue,
    summary: &preserves::Value<preserves::IOValue>,
    receipt_ref: &str,
) -> super::Outcome<()> {
    let inputs = molten::fabric_consistency::chaoscontrol::conformance::guestbundle::retained_inputs(value)
        .map_err(super::denied)?;
    let imported =
        molten::fabric_consistency::chaoscontrol::conformance::guestbundle::import(&inputs).map_err(super::denied)?;
    if imported.receipt_ref != receipt_ref {
        return Err(molten::failures::Failure::invalid_harness(
            "ChaosControl guest receipt differs from its retained inputs",
        ));
    }
    let summary: &preserves::IOValue = summary.into();
    println!("{}", molten::codec::to_text(summary)?);
    Ok(())
}
