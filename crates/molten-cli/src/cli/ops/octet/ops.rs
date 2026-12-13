type Artifacts = super::command::Artifacts;
type Command = super::OctetCommand;
type Outcome<T> = molten::failures::Result<T>;
type Remediation = super::command::Remediation;
type Review = super::command::Review;
type SourceGate = super::command::SourceGate;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Gate {
            artifacts,
            profile,
            receipt_out,
        } => {
            let evaluation = molten::quality::evaluate_octet_gate(&molten::quality::OctetGateInput {
                artifacts_dir: artifacts.clone(),
                profile,
            })?;
            crate::cli::shared::io::emit_named_receipt(
                receipt_out.as_ref(),
                "octet gate receipt",
                &evaluation.receipt_value,
            )?;
            if evaluation.decision != "pass" {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "octet gate denied receipt={} artifacts={}",
                    evaluation.receipt_ref,
                    artifacts.display()
                )));
            }
            println!("octet gate pass receipt={}", evaluation.receipt_ref);
            Ok(())
        }
        Command::SourceGate { command } => run_source_gate(command),
        Command::Baseline { command } => super::baseline::run(command),
        Command::Review { command } => run_review(command),
        Command::Artifacts { command } => run_artifacts(command),
        Command::Remediation { command } => run_remediation(command),
    }
}

fn run_remediation(command: Remediation) -> Outcome<()> {
    match command {
        Remediation::Plan {
            artifacts,
            lib_artifacts,
            focused_object_corpus,
            receipt_out,
        } => {
            let plan = molten::remediator::build_plan(&molten::remediator::PlanInput {
                artifacts_dir: artifacts,
                lib_artifacts_dir: lib_artifacts,
                focused_object_corpus,
            })?;
            crate::cli::shared::io::emit_named_receipt(receipt_out.as_ref(), "octet remediation plan", &plan.value)?;
            println!("octet remediation plan receipt={}", plan.plan_ref);
            Ok(())
        }
    }
}

fn run_source_gate(command: SourceGate) -> Outcome<()> {
    match command {
        SourceGate::Validate {
            consumer,
            subject,
            gate_receipt,
            source_scope,
            receipt_out,
        } => {
            let receipt_value = crate::cli::shared::io::read_preserves_file(&gate_receipt)?;
            let validation =
                molten::quality::validate_octet_source_gate(&molten::quality::OctetSourceGateValidationInput {
                    consumer,
                    subject_ref: subject,
                    receipt_value: Some(receipt_value),
                    source_scope,
                })?;
            crate::cli::shared::io::emit_named_receipt(
                receipt_out.as_ref(),
                "octet source gate validation",
                &validation.value,
            )?;
            if validation.decision != "pass" {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "octet source gate validation denied receipt={}",
                    validation.validation_ref
                )));
            }
            println!("octet source gate validation pass receipt={}", validation.validation_ref);
            Ok(())
        }
    }
}

fn run_artifacts(command: Artifacts) -> Outcome<()> {
    match command {
        Artifacts::Import {
            artifacts,
            ledger,
            receipt_out,
        } => {
            let imported =
                molten::quality::import_octet_artifacts_to_ledger(&molten::quality::OctetArtifactLedgerInput {
                    artifacts_dir: artifacts,
                    ledger_root: ledger.clone(),
                })?;
            crate::cli::shared::io::emit_named_receipt(
                receipt_out.as_ref(),
                "octet artifact ledger receipt",
                &imported.receipt_value,
            )?;
            println!(
                "octet artifacts import decision={} receipt={} imported={} ledger={}",
                imported.decision,
                imported.receipt_ref,
                imported.imported_refs.len(),
                ledger.display()
            );
            Ok(())
        }
    }
}

fn run_review(command: Review) -> Outcome<()> {
    match command {
        Review::Write {
            out,
            profile,
            expires_at,
            finding_keys,
            rationale,
        } => {
            let review = molten::quality::build_octet_review_manifest(&molten::quality::OctetReviewManifestInput {
                profile,
                expires_at,
                finding_keys,
                rationale,
            })?;
            crate::cli::shared::io::write_file(&out, &molten::codec::to_text(&review.review_value)?)?;
            println!("octet review manifest {} written to {}", review.review_ref, out.display());
            Ok(())
        }
    }
}
