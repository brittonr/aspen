//! Disposable live rail commands; none grants production or release admission.

#[derive(Debug, clap::Subcommand)]
pub enum Command {
    Adapter {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        response: std::path::PathBuf,
        #[arg(long)]
        authority_root: std::path::PathBuf,
        #[arg(long)]
        client_key: std::path::PathBuf,
    },
    Generate {
        #[arg(long)]
        profile: std::path::PathBuf,
        #[arg(long)]
        plan: std::path::PathBuf,
        #[arg(long)]
        metadata: Option<std::path::PathBuf>,
    },
    Check {
        #[arg(long)]
        checker: std::path::PathBuf,
        #[arg(long)]
        history: std::path::PathBuf,
        #[arg(long)]
        work_root: std::path::PathBuf,
        #[arg(long)]
        report: std::path::PathBuf,
    },
    Import {
        #[arg(long)]
        expected: std::path::PathBuf,
        #[arg(long)]
        evidence: std::path::PathBuf,
        #[arg(long)]
        checker: std::path::PathBuf,
        #[arg(long)]
        reference_checker: Option<std::path::PathBuf>,
        #[arg(long)]
        work_root: std::path::PathBuf,
        #[arg(long)]
        ledger: std::path::PathBuf,
        #[arg(long)]
        receipt: std::path::PathBuf,
    },
    Intake {
        #[arg(long)]
        campaign: std::path::PathBuf,
        #[arg(long)]
        fault: std::path::PathBuf,
        #[arg(long)]
        checker: std::path::PathBuf,
        #[arg(long)]
        reference_checker: Option<std::path::PathBuf>,
        #[arg(long)]
        identities: std::path::PathBuf,
        #[arg(long)]
        expected_out: std::path::PathBuf,
        #[arg(long)]
        evidence_out: std::path::PathBuf,
    },
    Compare {
        #[arg(long)]
        profiles: std::path::PathBuf,
        #[arg(long)]
        report: std::path::PathBuf,
    },
    Provision {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        operator_key: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        grant: std::path::PathBuf,
        #[arg(long)]
        probe_key: std::path::PathBuf,
    },
    VerifyReadiness {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        node_id: String,
        #[arg(long)]
        source_binding_ref: String,
        #[arg(long)]
        startup_receipt: std::path::PathBuf,
        #[arg(long)]
        health_receipt: std::path::PathBuf,
        #[arg(long)]
        endpoint_proof: std::path::PathBuf,
    },
    Service {
        #[command(subcommand)]
        command: ServiceCommand,
    },
    MechanismProfile {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    ExperimentalConfig {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    LiveAuthority {
        #[arg(long)]
        cohort: std::path::PathBuf,
        #[arg(long)]
        keys: std::path::PathBuf,
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        controller: bool,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    TransportKey {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        key: std::path::PathBuf,
    },
    /// Lower one environment policy of the registration export to canonical packed Preserves.
    ProductionPolicyExport {
        #[arg(long)]
        registration: std::path::PathBuf,
        #[arg(long)]
        environment: String,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Verify an exported policy against its declaration and decide on one startup source binding.
    VerifyProductionPolicy {
        #[arg(long)]
        environment: String,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        /// The startup source binding ref (BLAKE3 of `binding.json`) of the runtime to decide for.
        #[arg(long)]
        source_binding_ref: String,
    },
    /// Run one denial-mode cohort campaign (`molten.live-cohort-campaign.v1`); `--dry-run` drives
    /// the in-memory cohort and contacts no host.
    Campaign {
        #[arg(long)]
        config: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Assemble a `molten.production-evidence-bundle.v1`, authenticated against the exported
    /// environment declaration's keys, and print `evidence.<class>`.
    EvidenceBundle {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        root: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Re-verify a bundle against its artifacts and the environment declaration's keys and print
    /// `evidence.<class>`.
    VerifyEvidenceBundle {
        #[arg(long)]
        bundle: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Re-verify bundles against the policy's environment declaration and check they are exactly
    /// the evidence an exported policy binds, each assembled for its environment and startup
    /// source binding.
    VerifyPolicyEvidence {
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long = "bundle", required = true)]
        bundles: Vec<std::path::PathBuf>,
        #[arg(long)]
        root: std::path::PathBuf,
    },
}

#[derive(Debug, clap::Subcommand)]
pub enum ServiceCommand {
    Init {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    Serve {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    Status {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    Stop {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
}

pub fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        Command::Adapter {
            request,
            response,
            authority_root,
            client_key,
        } => authenticated::run(request, response, authority_root, client_key),
        Command::Generate {
            profile,
            plan,
            metadata,
        } => generated(profile, plan, metadata),
        Command::Check {
            checker,
            history,
            work_root,
            report,
        } => {
            let checker: molten::live_reliability::checker::Admitted = read(&checker)?;
            if !checker.is_admissible() {
                return Err(molten::failures::Failure::invalid_harness("checker-admission"));
            }
            // r[impl molten.testing.live_reliability_import_bounds]
            let limit = molten::live_reliability::evidence::max_document_bytes(checker.max_bytes as u64);
            let (checked, _) = checked(&checker, None, &read_bounded(&history, limit)?, &work_root)?;
            write(&report, checked.report())
        }
        Command::Import {
            expected,
            evidence,
            checker,
            reference_checker,
            work_root,
            ledger,
            receipt,
        } => {
            let paths = importing::Paths {
                expected,
                evidence,
                checker,
                reference_checker,
                work_root,
                ledger,
                receipt,
            };
            importing::run(paths)
        }
        Command::Intake {
            campaign,
            fault,
            checker,
            reference_checker,
            identities,
            expected_out,
            evidence_out,
        } => intake::run(intake::Paths {
            campaign,
            fault,
            checker,
            reference_checker,
            identities,
            expected_out,
            evidence_out,
        }),
        Command::Compare { profiles, report } => {
            let profiles: Vec<molten::live_reliability::comparison::ProfileEvidence> = read(&profiles)?;
            let comparison = molten::live_reliability::comparison::compare(&profiles)
                .map_err(|issue| molten::failures::Failure::invalid_harness(format!("comparison-denied:{issue:?}")))?;
            write(&report, &comparison)
        }
        Command::Provision {
            state_root,
            operator_key,
            policy,
            grant,
            probe_key,
        } => provisioning::run(state_root, operator_key, policy, grant, probe_key),
        Command::VerifyReadiness {
            state_root,
            node_id,
            source_binding_ref,
            startup_receipt,
            health_receipt,
            endpoint_proof,
        } => verifying::run(verifying::Paths {
            state_root,
            node_id,
            source_binding_ref,
            startup_receipt,
            health_receipt,
            endpoint_proof,
        }),
        Command::Service { command } => match command {
            ServiceCommand::Init { state_root } => service("init", state_root),
            ServiceCommand::Serve { state_root } => service("serve", state_root),
            ServiceCommand::Status { state_root } => service("status", state_root),
            ServiceCommand::Stop { state_root } => service("stop", state_root),
        },
        Command::MechanismProfile { input, out } => {
            let input = read(&input)?;
            write(&out, &molten::live_reliability::service::profiles::experimental(input)?)
        }
        Command::ExperimentalConfig { input, out } => {
            let input = read(&input)?;
            write(&out, &molten::live_reliability::service::recipe::materialize(input)?)
        }
        Command::LiveAuthority {
            cohort,
            keys,
            node,
            controller,
            out,
        } => deploying::live_authority(deploying::Paths {
            cohort,
            keys,
            node,
            controller,
            out,
        }),
        Command::TransportKey { state_root, key } => deploying::transport_key(state_root, key),
        Command::ProductionPolicyExport {
            registration,
            environment,
            out,
        } => deploying::export_policy(&registration, &environment, &out),
        Command::VerifyProductionPolicy {
            environment,
            policy,
            environment_declaration,
            source_binding_ref,
        } => deploying::verify_policy(deploying::VerifyPaths {
            environment,
            policy,
            declaration: environment_declaration,
            source_binding_ref,
        }),
        Command::Campaign { config, out, dry_run } => {
            campaigns::campaigning::run(campaigns::campaigning::Paths { config, out, dry_run })
        }
        Command::EvidenceBundle {
            input,
            environment_declaration,
            root,
            out,
        } => campaigns::bundling::assemble(input, environment_declaration, root, out),
        Command::VerifyEvidenceBundle {
            bundle,
            environment_declaration,
            root,
        } => campaigns::bundling::verify(bundle, environment_declaration, root),
        Command::VerifyPolicyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        } => campaigns::bundling::verify_policy_evidence(policy, environment_declaration, bundles, root),
    }
}

/// Long-workload plans (snapshot catch-up) exceed 1 MiB; every input stays bounded. Inputs that
/// carry a history are read under `evidence::max_input_bytes` of their admitted evidence bound
/// instead.
const MAX_INPUT_BYTES: u64 = 16 * 1_048_576;

fn read<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> molten::failures::Result<T> {
    read_bounded(path, MAX_INPUT_BYTES)
}

fn read_bounded<T: serde::de::DeserializeOwned>(path: &std::path::Path, limit: u64) -> molten::failures::Result<T> {
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bounded = std::io::Read::take(file, limit + 1);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut bounded, &mut bytes).map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > limit {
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

fn generated(
    profile: std::path::PathBuf,
    plan: std::path::PathBuf,
    metadata: Option<std::path::PathBuf>,
) -> molten::failures::Result<()> {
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
