pub fn run(command: super::Command) -> molten::failures::Result<()> {
    match command {
        super::Command::Adapter { .. }
        | super::Command::Generate { .. }
        | super::Command::Check { .. }
        | super::Command::Compare { .. } => run_verification(command),
        super::Command::Import { .. } | super::Command::Intake { .. } => run_import_and_intake(command),
        super::Command::Provision { .. } | super::Command::VerifyReadiness { .. } => {
            run_provision_and_readiness(command)
        }
        super::Command::Service { .. }
        | super::Command::MechanismProfile { .. }
        | super::Command::ExperimentalConfig { .. }
        | super::Command::LiveAuthority { .. }
        | super::Command::TransportKey { .. }
        | super::Command::ProductionPolicyExport { .. }
        | super::Command::VerifyProductionPolicy { .. } => run_service_and_deploy(command),
        super::Command::Campaign { .. }
        | super::Command::EvidenceBundle { .. }
        | super::Command::VerifyEvidenceBundle { .. }
        | super::Command::VerifyPolicyEvidence { .. } => run_campaign_and_evidence(command),
    }
}

fn run_check(
    checker: std::path::PathBuf,
    history: std::path::PathBuf,
    work_root: std::path::PathBuf,
    report: std::path::PathBuf,
) -> molten::failures::Result<()> {
    let checker: molten::live_reliability::checker::Admitted = super::read(&checker)?;
    if !checker.is_admissible() {
        return Err(molten::failures::Failure::invalid_harness("checker-admission"));
    }
    // r[impl molten.testing.live_reliability_import_bounds]
    let limit_bytes = molten::live_reliability::evidence::max_document_bytes(checker.max_bytes as u64);
    let (checked, _) = super::checked(&checker, None, &super::read_bounded(&history, limit_bytes)?, &work_root)?;
    super::write(&report, checked.report())
}

fn run_verification(command: super::Command) -> molten::failures::Result<()> {
    match command {
        super::Command::Adapter {
            request,
            response,
            authority_root,
            client_key,
        } => super::authenticated::run(request, response, authority_root, client_key),
        super::Command::Generate {
            profile,
            plan,
            metadata,
        } => super::generated(profile, plan, metadata),
        super::Command::Check {
            checker,
            history,
            work_root,
            report,
        } => run_check(checker, history, work_root, report),
        super::Command::Compare { profiles, report } => {
            let profiles: Vec<molten::live_reliability::comparison::ProfileEvidence> = super::read(&profiles)?;
            let comparison = molten::live_reliability::comparison::compare(&profiles)
                .map_err(|issue| molten::failures::Failure::invalid_harness(format!("comparison-denied:{issue:?}")))?;
            super::write(&report, &comparison)
        }
        super::Command::Import { .. }
        | super::Command::Intake { .. }
        | super::Command::Provision { .. }
        | super::Command::VerifyReadiness { .. }
        | super::Command::Service { .. }
        | super::Command::MechanismProfile { .. }
        | super::Command::ExperimentalConfig { .. }
        | super::Command::LiveAuthority { .. }
        | super::Command::TransportKey { .. }
        | super::Command::ProductionPolicyExport { .. }
        | super::Command::VerifyProductionPolicy { .. }
        | super::Command::Campaign { .. }
        | super::Command::EvidenceBundle { .. }
        | super::Command::VerifyEvidenceBundle { .. }
        | super::Command::VerifyPolicyEvidence { .. } => {
            Err(molten::failures::Failure::invalid_harness("unexpected reliability verification command"))
        }
    }
}

fn run_import_and_intake(command: super::Command) -> molten::failures::Result<()> {
    match command {
        super::Command::Import {
            expected,
            evidence,
            checker,
            reference_checker,
            work_root,
            ledger,
            receipt,
        } => super::importing::run(super::importing::Paths {
            expected,
            evidence,
            checker,
            reference_checker,
            work_root,
            ledger,
            receipt,
        }),
        super::Command::Intake {
            campaign,
            fault,
            checker,
            reference_checker,
            identities,
            expected_out,
            evidence_out,
        } => super::intake::run(super::intake::Paths {
            campaign,
            fault,
            checker,
            reference_checker,
            identities,
            expected_out,
            evidence_out,
        }),
        super::Command::Adapter { .. }
        | super::Command::Generate { .. }
        | super::Command::Check { .. }
        | super::Command::Compare { .. }
        | super::Command::Provision { .. }
        | super::Command::VerifyReadiness { .. }
        | super::Command::Service { .. }
        | super::Command::MechanismProfile { .. }
        | super::Command::ExperimentalConfig { .. }
        | super::Command::LiveAuthority { .. }
        | super::Command::TransportKey { .. }
        | super::Command::ProductionPolicyExport { .. }
        | super::Command::VerifyProductionPolicy { .. }
        | super::Command::Campaign { .. }
        | super::Command::EvidenceBundle { .. }
        | super::Command::VerifyEvidenceBundle { .. }
        | super::Command::VerifyPolicyEvidence { .. } => {
            Err(molten::failures::Failure::invalid_harness("unexpected reliability import command"))
        }
    }
}

fn run_provision_and_readiness(command: super::Command) -> molten::failures::Result<()> {
    match command {
        super::Command::Provision {
            state_root,
            operator_key,
            policy,
            grant,
            probe_key,
        } => super::provisioning::run(state_root, operator_key, policy, grant, probe_key),
        super::Command::VerifyReadiness {
            state_root,
            node_id,
            source_binding_ref,
            startup_receipt,
            health_receipt,
            endpoint_proof,
        } => super::verifying::run(super::verifying::Paths {
            state_root,
            node_id,
            source_binding_ref,
            startup_receipt,
            health_receipt,
            endpoint_proof,
        }),
        super::Command::Adapter { .. }
        | super::Command::Generate { .. }
        | super::Command::Check { .. }
        | super::Command::Compare { .. }
        | super::Command::Import { .. }
        | super::Command::Intake { .. }
        | super::Command::Service { .. }
        | super::Command::MechanismProfile { .. }
        | super::Command::ExperimentalConfig { .. }
        | super::Command::LiveAuthority { .. }
        | super::Command::TransportKey { .. }
        | super::Command::ProductionPolicyExport { .. }
        | super::Command::VerifyProductionPolicy { .. }
        | super::Command::Campaign { .. }
        | super::Command::EvidenceBundle { .. }
        | super::Command::VerifyEvidenceBundle { .. }
        | super::Command::VerifyPolicyEvidence { .. } => {
            Err(molten::failures::Failure::invalid_harness("unexpected reliability readiness command"))
        }
    }
}

fn run_service_and_deploy(command: super::Command) -> molten::failures::Result<()> {
    match command {
        super::Command::Service { command } => match command {
            super::ServiceCommand::Init { state_root } => super::service("init", state_root),
            super::ServiceCommand::Serve { state_root } => super::service("serve", state_root),
            super::ServiceCommand::Status { state_root } => super::service("status", state_root),
            super::ServiceCommand::Stop { state_root } => super::service("stop", state_root),
        },
        super::Command::MechanismProfile { input, out } => {
            let input = super::read(&input)?;
            super::write(&out, &molten::live_reliability::service::profiles::experimental(input)?)
        }
        super::Command::ExperimentalConfig { input, out } => {
            let input = super::read(&input)?;
            super::write(&out, &molten::live_reliability::service::recipe::materialize(input)?)
        }
        super::Command::LiveAuthority {
            cohort,
            keys,
            node,
            controller,
            out,
        } => super::deploying::live_authority(super::deploying::Paths {
            cohort,
            keys,
            node,
            controller,
            out,
        }),
        super::Command::TransportKey { state_root, key } => super::deploying::transport_key(state_root, key),
        super::Command::ProductionPolicyExport {
            registration,
            environment,
            out,
        } => super::deploying::export_policy(&registration, &environment, &out),
        super::Command::VerifyProductionPolicy {
            environment,
            policy,
            environment_declaration,
            source_binding_ref,
        } => super::deploying::verify_policy(super::deploying::VerifyPaths {
            environment,
            policy,
            declaration: environment_declaration,
            source_binding_ref,
        }),
        super::Command::Adapter { .. }
        | super::Command::Generate { .. }
        | super::Command::Check { .. }
        | super::Command::Compare { .. }
        | super::Command::Import { .. }
        | super::Command::Intake { .. }
        | super::Command::Provision { .. }
        | super::Command::VerifyReadiness { .. }
        | super::Command::Campaign { .. }
        | super::Command::EvidenceBundle { .. }
        | super::Command::VerifyEvidenceBundle { .. }
        | super::Command::VerifyPolicyEvidence { .. } => {
            Err(molten::failures::Failure::invalid_harness("unexpected reliability service command"))
        }
    }
}

fn run_campaign_and_evidence(command: super::Command) -> molten::failures::Result<()> {
    match command {
        super::Command::Campaign { config, out, dry_run } => {
            super::campaigns::campaigning::run(super::campaigns::campaigning::Paths { config, out, dry_run })
        }
        super::Command::EvidenceBundle {
            input,
            environment_declaration,
            root,
            out,
        } => super::campaigns::bundling::assemble(input, environment_declaration, root, out),
        super::Command::VerifyEvidenceBundle {
            bundle,
            environment_declaration,
            root,
        } => super::campaigns::bundling::verify(bundle, environment_declaration, root),
        super::Command::VerifyPolicyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        } => super::campaigns::bundling::verify_policy_evidence(policy, environment_declaration, bundles, root),
        super::Command::Adapter { .. }
        | super::Command::Generate { .. }
        | super::Command::Check { .. }
        | super::Command::Compare { .. }
        | super::Command::Import { .. }
        | super::Command::Intake { .. }
        | super::Command::Provision { .. }
        | super::Command::VerifyReadiness { .. }
        | super::Command::Service { .. }
        | super::Command::MechanismProfile { .. }
        | super::Command::ExperimentalConfig { .. }
        | super::Command::LiveAuthority { .. }
        | super::Command::TransportKey { .. }
        | super::Command::ProductionPolicyExport { .. }
        | super::Command::VerifyProductionPolicy { .. } => {
            Err(molten::failures::Failure::invalid_harness("unexpected reliability campaign command"))
        }
    }
}
