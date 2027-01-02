type Command = super::GateCommand;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Check {
            artifact,
            failure_out,
            receipt_out,
        } => run_check(artifact, failure_out, receipt_out),
        Command::ReleaseProfile(args) => run_release_profile(*args),
    }
}

fn run_release_profile(args: super::def::ReleaseProfileArgs) -> Outcome<()> {
    let validation = molten::release_profile_core::validate(&molten::release_profile_core::Input {
        profile_id: args.profile_id,
        tier: args.tier,
        candidate_ref: args.candidate_ref,
        evidence_refs: molten::release_profile_core::EvidenceRefs {
            source_gate_ref: args.source_gate_ref,
            policy_ref: args.policy_ref,
            octet_ref: args.octet_ref,
            cairn_ref: args.cairn_ref,
            stack_provenance_ref: args.stack_provenance_ref,
            production_profile_ref: args.production_profile_ref,
        },
        freshness: molten::release_profile_core::Freshness {
            expected_generated_export_ref: args.expected_generated_export_ref,
            actual_generated_export_ref: args.actual_generated_export_ref,
        },
        stack_provenance_required: args.stack_provenance_required,
        accepted_valence_policy_hashes: args.accepted_valence_policy_hashes,
        caveats: args.caveats,
    })?;
    debug_assert!(!validation.decision.is_empty(), "release profile decision must be non-empty");
    debug_assert!(!validation.validation_ref.is_empty(), "release profile validation ref must be non-empty");
    crate::app::shared::io::emit_named_receipt(args.out.as_ref(), "gate receipt", &validation.value)?;
    if validation.decision == "deny" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "release profile denied: {}",
            validation.diagnostics.join(",")
        )));
    }
    eprintln!("release profile pass ref={}", validation.validation_ref);
    Ok(())
}

fn run_check(
    artifact: std::path::PathBuf,
    failure_out: Option<std::path::PathBuf>,
    receipt_out: Option<std::path::PathBuf>,
) -> Outcome<()> {
    let artifact_value =
        crate::app::shared::io::read_preserves_file_with_failure(&artifact, failure_out.as_ref(), "validate")?;
    let check = match molten::testbed::check_value(&artifact_value) {
        Ok(check) => check,
        Err(error) => {
            crate::app::shared::io::write_optional_artifact_failure(
                failure_out.as_ref(),
                "validate",
                &error,
                &artifact_value,
            )?;
            return Err(error);
        }
    };
    let receipt = molten::testbed::receipt_value(&check);
    debug_assert!(!artifact.as_os_str().is_empty(), "checked artifact path must be non-empty");
    debug_assert!(artifact.exists(), "checked artifact file must exist on disk");
    if let Err(error) = crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "gate receipt", &receipt) {
        crate::app::shared::io::write_optional_artifact_failure(
            failure_out.as_ref(),
            "export",
            &error,
            &artifact_value,
        )?;
        return Err(error);
    }
    Ok(())
}
