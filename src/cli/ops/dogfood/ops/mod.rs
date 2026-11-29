#[path = "local.rs"]
mod host;
mod local {
    pub(super) use super::host::*;
}
mod release;

type Command = super::command::Command;
type Outcome<T> = molten::error::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        command @ Command::LocalNode { .. } => local::local_node(command),
        command @ Command::NixReleaseExport { .. } => local::nix_release_export(command),
        command @ Command::NixReleaseVerify { .. } => local::nix_release_verify(command),
        command @ Command::ReleaseBundleExport { .. } => release::bundle_export(command),
        command @ Command::ReleaseBundleVerify { .. } => release::bundle_verify(command),
        command @ Command::ReleasePromote { .. } => release::promote(command),
        command @ Command::CairnValidate { .. } => release::cairn_validate(command),
        command @ Command::ReleasePromotionSummary { .. } => release::promotion_summary(command),
        command @ Command::ReleaseExport { .. } => release::export(command),
        command @ Command::ReleaseExportVerify { .. } => release::export_verify(command),
        Command::Show { artifact } => show(artifact),
        Command::VerifyDecision { artifact, expect } => verify_decision(&artifact, &expect),
    }
}

fn show(artifact: std::path::PathBuf) -> Outcome<()> {
    let value = super::io::read_preserves_file(&artifact)?;
    println!("{}", molten::operator_dogfood::operator_dogfood_summary(&value)?);
    Ok(())
}

fn verify_decision(artifact: &std::path::Path, expect: &str) -> Outcome<()> {
    let value = super::io::read_preserves_file(artifact)?;
    let readback = molten::operator_dogfood::operator_dogfood_decision(&value)?;
    if readback.decision != expect {
        return Err(molten::error::Failure::invalid_harness(format!(
            "dogfood {} {} records decision {}; expected {expect}",
            readback.kind, readback.receipt_ref, readback.decision
        )));
    }
    println!(
        "dogfood verify-decision kind={} receipt={} decision={}",
        readback.kind, readback.receipt_ref, readback.decision
    );
    Ok(())
}

fn wrong_handler(name: &str) -> molten::error::Failure {
    molten::error::Failure::invalid_harness(format!("dogfood {name} handler called with another command"))
}
