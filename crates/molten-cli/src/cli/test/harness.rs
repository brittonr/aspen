type PathBuf = std::path::PathBuf;
type IoValue = preserves::IOValue;
type MoltenError = molten::failures::Failure;
type Result<T> = molten::failures::Result<T>;

fn replay_report_value(report_value: &IoValue) -> Result<molten::testbed::ReplayOutcome> {
    molten::testbed::replay_report_value(report_value)
}

fn run_suite_value(value: &IoValue) -> Result<molten::testbed::HarnessRun> {
    molten::testbed::run_suite_value(value)
}

fn suite_failure_value(phase: &str, error: &MoltenError, suite_value: &IoValue) -> Result<IoValue> {
    molten::testbed::suite_failure_value(phase, error, suite_value)
}

fn to_text(value: &IoValue) -> Result<String> {
    molten::codec::to_text(value)
}

pub(crate) fn run_harness_suite_command(suite: PathBuf, report_out: Option<PathBuf>) -> Result<()> {
    let suite_value =
        crate::cli::shared::io::read_preserves_file_with_failure(&suite, report_out.as_ref(), "preflight")?;
    let run = match run_suite_value(&suite_value) {
        Ok(run) => run,
        Err(error) => {
            let phase = run_failure_phase(&error);
            write_optional_suite_failure(report_out.as_ref(), phase, &error, &suite_value)?;
            return Err(error);
        }
    };
    let report_text = to_text(&run.report_value)?;
    if let Some(path) = report_out {
        crate::cli::shared::io::write_file(&path, &report_text)?;
        println!("report {} written to {}", run.report_ref, path.display());
    } else {
        println!("{report_text}");
        eprintln!("report {}", run.report_ref);
    }
    Ok(())
}

pub(crate) fn run_harness_replay_command(report: PathBuf, failure_out: Option<PathBuf>) -> Result<()> {
    let report_value =
        crate::cli::shared::io::read_preserves_file_with_failure(&report, failure_out.as_ref(), "replay")?;
    let replay = match replay_report_value(&report_value) {
        Ok(replay) => replay,
        Err(error) => {
            crate::cli::shared::io::write_optional_report_failure(
                failure_out.as_ref(),
                "replay",
                &error,
                &report_value,
            )?;
            return Err(error);
        }
    };
    println!(
        "replay ok expected={} actual={} final_state={}",
        replay.expected_report_ref, replay.actual_report_ref, replay.final_state_hash
    );
    Ok(())
}

fn run_failure_phase(error: &MoltenError) -> &'static str {
    match error {
        MoltenError::InvalidHarness(_) => "preflight",
        MoltenError::Io(_)
        | MoltenError::NodeStateWriteOpenDenied { .. }
        | MoltenError::NodeStatusHealthOpenDenied { .. }
        | MoltenError::Preserves(_)
        | MoltenError::HarnessDivergence(_)
        | MoltenError::Classified { .. } => "execute",
    }
}

fn write_optional_suite_failure(
    path: Option<&PathBuf>,
    phase: &'static str,
    error: &MoltenError,
    suite_value: &IoValue,
) -> Result<()> {
    let failure = suite_failure_value(phase, error, suite_value)?;
    crate::cli::shared::io::emit_failure(path, &failure)
}
