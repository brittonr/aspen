type Command = super::ReportCommand;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Show { report } => {
            let report_value = crate::cli::shared::io::read_preserves_file(&report)?;
            println!("{}", report_show_summary(&report_value)?);
            Ok(())
        }
        Command::Validate { report, failure_out } => {
            let report_value =
                crate::cli::shared::io::read_preserves_file_with_failure(&report, failure_out.as_ref(), "validate")?;
            let validation = match molten::testbed::validate_report_value(&report_value) {
                Ok(validation) => validation,
                Err(error) => {
                    crate::cli::shared::io::write_optional_report_failure(
                        failure_out.as_ref(),
                        "validate",
                        &error,
                        &report_value,
                    )?;
                    return Err(error);
                }
            };
            let replay = match molten::testbed::replay_report_value(&report_value) {
                Ok(replay) => replay,
                Err(error) => {
                    crate::cli::shared::io::write_optional_report_failure(
                        failure_out.as_ref(),
                        "validate",
                        &error,
                        &report_value,
                    )?;
                    return Err(error);
                }
            };
            println!(
                "report validate ok report={} suite={} observations={} final_state={} replay_actual={}",
                validation.report_ref,
                validation.suite_ref,
                validation.observations,
                validation.final_state_hash,
                replay.actual_report_ref
            );
            Ok(())
        }
    }
}

fn report_show_summary(report_value: &preserves::IOValue) -> Outcome<String> {
    let report_error = match molten::testbed::report_summary(report_value) {
        Ok(summary) => return Ok(summary),
        Err(error) => error,
    };
    if let Ok(summary) = molten::testbed::failure_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = molten::testbed::repro_bundle_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = molten::testbed::receipt_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = molten::testbed::repro_verify_receipt_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = molten::proofs::signed_receipt_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = molten::vault::fixture_report_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = molten::vault::secrets_summary(report_value) {
        return Ok(summary);
    }
    if let Ok(summary) = crate::cli_remote::remote_dataspace_gate_summary(report_value) {
        return Ok(summary);
    }
    Err(report_error)
}
