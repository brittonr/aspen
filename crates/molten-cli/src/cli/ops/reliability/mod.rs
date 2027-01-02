//! Disposable live rail commands; none grants production or release admission.

#[path = "cli/args.rs"]
mod args;
#[path = "cli/dispatch.rs"]
mod dispatch;

pub use self::args::Command;
pub use self::args::ServiceCommand;
pub use self::dispatch::run;

/// Long-workload plans (snapshot catch-up) exceed 1 MiB; every input stays bounded. Inputs that
/// carry a history are read under `evidence::max_input_bytes` of their admitted evidence bound
/// instead.
const MAX_INPUT_BYTES: u64 = 16 * 1_048_576;

fn read<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> molten::failures::Result<T> {
    read_bounded(path, MAX_INPUT_BYTES)
}

fn read_bounded<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
    limit_bytes: u64,
) -> molten::failures::Result<T> {
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bounded = std::io::Read::take(file, limit_bytes.saturating_add(1));
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut bounded, &mut bytes).map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > limit_bytes {
        return Err(molten::failures::Failure::invalid_harness("input-frame-bound"));
    }
    serde_json::from_slice(&bytes).map_err(|error| molten::failures::Failure::invalid_harness(error.to_string()))
}

fn write<T: serde::Serialize>(path: &std::path::Path, value: &T) -> molten::failures::Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| molten::failures::Failure::invalid_harness(error.to_string()))?;
    std::fs::write(path, bytes).map_err(molten::failures::Failure::from)
}

mod authenticated;
mod campaigns;
mod deploying;
mod importing;
mod intake;
mod provisioning;
mod verifying;

fn checked(
    checker: &molten::live_reliability::checker::Admitted,
    reference: Option<&molten::live_reliability::checker::Admitted>,
    history: &serde_json::Value,
    work_root: &std::path::Path,
) -> molten::failures::Result<(
    molten::live_reliability::checker::CheckedReport,
    Option<molten::live_reliability::checker::CheckedReport>,
)> {
    let root = cap_std::fs::Dir::open_ambient_dir(work_root, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    molten::live_reliability::checker::run_pair(checker, reference, &molten::live_reliability::checker::Files {
        root: &root,
        history,
    })
    .map_err(molten::failures::Failure::invalid_harness)
}

struct CheckPaths {
    checker: std::path::PathBuf,
    history: std::path::PathBuf,
    work_root: std::path::PathBuf,
    report: std::path::PathBuf,
}

fn run_check(paths: CheckPaths) -> molten::failures::Result<()> {
    let checker: molten::live_reliability::checker::Admitted = read(&paths.checker)?;
    if !checker.is_admissible() {
        return Err(molten::failures::Failure::invalid_harness("checker-admission"));
    }
    // r[impl molten.testing.live_reliability_import_bounds]
    let limit_bytes = molten::live_reliability::evidence::max_document_bytes(checker.max_bytes as u64);
    let (checked, _) = checked(&checker, None, &read_bounded(&paths.history, limit_bytes)?, &paths.work_root)?;
    write(&paths.report, checked.report())
}

struct GeneratedPaths {
    profile: std::path::PathBuf,
    plan: std::path::PathBuf,
    metadata: Option<std::path::PathBuf>,
}

fn generated(paths: GeneratedPaths) -> molten::failures::Result<()> {
    let GeneratedPaths {
        profile,
        plan,
        metadata,
    } = paths;
    let profile = read::<molten::live_reliability::profile::Register>(&profile)?;
    let admitted = molten::live_reliability::profile::admit(&profile)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("profile-denied:{error:?}")))?;
    let generated = molten::live_reliability::generator::generate(&admitted)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("plan-denied:{error:?}")))?;
    write(&plan, &generated)?;
    if let Some(metadata) = metadata {
        let plan_ref = molten::live_reliability::profile::canonical_ref(&generated)
            .map_err(|error| molten::failures::Failure::invalid_harness(format!("plan-encoding:{error:?}")))?;
        write(&metadata, &serde_json::json!({"profile_ref":admitted.profile_ref(),"plan_ref":plan_ref}))?;
    }
    Ok(())
}

fn service(operation: &str, state_root: std::path::PathBuf) -> molten::failures::Result<()> {
    let root = molten::node_state::DirectoryRoot::open_existing(&state_root)?;
    let result = molten::live_reliability::service::command(operation, &root)?;
    println!(
        "{}",
        serde_json::to_string(&result)
            .map_err(|error| molten::failures::Failure::invalid_harness(error.to_string()))?
    );
    Ok(())
}

fn run_campaign_and_evidence(command: Command) -> molten::failures::Result<()> {
    match command {
        Command::Campaign { config, out, dry_run } => {
            campaigns::campaigning::run(campaigns::campaigning::Paths { config, out, dry_run })
        }
        Command::EvidenceBundle {
            input,
            environment_declaration,
            root,
            out,
        } => campaigns::bundling::assemble(campaigns::bundling::AssemblePaths {
            input,
            declaration: environment_declaration,
            root,
            out,
        }),
        Command::VerifyEvidenceBundle {
            bundle,
            environment_declaration,
            root,
        } => campaigns::bundling::verify(campaigns::bundling::VerifyPaths {
            path: bundle,
            declaration: environment_declaration,
            root,
        }),
        Command::VerifyPolicyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        } => campaigns::bundling::verify_policy_evidence(campaigns::bundling::PolicyEvidencePaths {
            policy,
            declaration: environment_declaration,
            bundles,
            root,
        }),
        Command::Adapter { .. }
        | Command::Generate { .. }
        | Command::Check { .. }
        | Command::Compare { .. }
        | Command::Import { .. }
        | Command::Intake { .. }
        | Command::Provision { .. }
        | Command::VerifyReadiness { .. }
        | Command::Service { .. }
        | Command::MechanismProfile { .. }
        | Command::ExperimentalConfig { .. }
        | Command::LiveAuthority { .. }
        | Command::TransportKey { .. }
        | Command::ProductionPolicyExport { .. }
        | Command::VerifyProductionPolicy { .. } => {
            Err(molten::failures::Failure::invalid_harness("unexpected reliability campaign command"))
        }
    }
}
