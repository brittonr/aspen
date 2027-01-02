type PathBuf = std::path::PathBuf;
type IoValue = preserves::IOValue;
type Failure = molten::failures::Failure;
type Result<T> = molten::failures::Result<T>;

fn replay_report_value(report_value: &IoValue) -> Result<molten::testbed::ReplayOutcome> {
    molten::testbed::replay_report_value(report_value)
}

fn run_suite_value(value: &IoValue) -> Result<molten::testbed::HarnessRun> {
    molten::testbed::run_suite_value(value)
}

fn suite_failure_value(phase: &str, error: &Failure, suite_value: &IoValue) -> Result<IoValue> {
    molten::testbed::suite_failure_value(phase, error, suite_value)
}

fn to_text(value: &IoValue) -> Result<String> {
    molten::codec::to_text(value)
}

pub(crate) fn run_harness_suite_command(suite: PathBuf, report_out: Option<PathBuf>) -> Result<()> {
    let suite_value =
        crate::app::shared::io::read_preserves_file_with_failure(&suite, report_out.as_ref(), "preflight")?;
    let run = match run_suite_value(&suite_value) {
        Ok(run) => run,
        Err(error) => {
            let phase = run_failure_phase(&error);
            write_optional_suite_failure(report_out.as_ref(), phase, &error, &suite_value)?;
            return Err(error);
        }
    };
    let report_text = to_text(&run.report_value)?;
    debug_assert!(!run.report_ref.is_empty(), "harness suite report ref must be non-empty");
    debug_assert!(!report_text.is_empty(), "encoded harness report must be non-empty");
    if let Some(path) = report_out {
        crate::app::shared::io::write_file(&path, &report_text)?;
        println!("report {} written to {}", run.report_ref, path.display());
    } else {
        println!("{report_text}");
        eprintln!("report {}", run.report_ref);
    }
    Ok(())
}

pub(crate) fn run_harness_replay_command(report: PathBuf, failure_out: Option<PathBuf>) -> Result<()> {
    let report_value =
        crate::app::shared::io::read_preserves_file_with_failure(&report, failure_out.as_ref(), "replay")?;
    let replay = match replay_report_value(&report_value) {
        Ok(replay) => replay,
        Err(error) => {
            crate::app::shared::io::write_optional_report_failure(
                failure_out.as_ref(),
                "replay",
                &error,
                &report_value,
            )?;
            return Err(error);
        }
    };
    debug_assert!(!replay.expected_report_ref.is_empty(), "replay expected report ref must be non-empty");
    debug_assert!(!replay.final_state_hash.is_empty(), "replay final state hash must be non-empty");
    println!(
        "replay ok expected={} actual={} final_state={}",
        replay.expected_report_ref, replay.actual_report_ref, replay.final_state_hash
    );
    Ok(())
}

fn run_failure_phase(error: &Failure) -> &'static str {
    match error {
        Failure::InvalidHarness(_) => "preflight",
        Failure::Io(_)
        | Failure::NodeStateWriteOpenDenied { .. }
        | Failure::NodeStatusHealthOpenDenied { .. }
        | Failure::Preserves(_)
        | Failure::HarnessDivergence(_)
        | Failure::Classified { .. } => "execute",
    }
}

fn write_optional_suite_failure(
    path: Option<&PathBuf>,
    phase: &'static str,
    error: &Failure,
    suite_value: &IoValue,
) -> Result<()> {
    let failure = suite_failure_value(phase, error, suite_value)?;
    crate::app::shared::io::emit_failure(path, &failure)
}
