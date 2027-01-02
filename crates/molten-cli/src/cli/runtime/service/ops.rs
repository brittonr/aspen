type Command = super::ServiceCommand;
type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

struct SuitePaths {
    suite: FilePath,
    out: FilePath,
}

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Run { suite, out } => run_runtime_suite(SuitePaths { suite, out }),
        Command::RunTwoService { out } => run_two_service(out),
        Command::Supervise { suite, out } => supervise_suite(SuitePaths { suite, out }),
        Command::RunSupervisionFixture { out } => run_supervision_fixture(out),
        Command::Show { report } => show_runtime(report),
        Command::ShowSupervision { report } => show_supervision(report),
        Command::GateSupervision { report, receipt_out } => gate_supervision(report, receipt_out),
        Command::Replay { report } => replay_runtime(report),
        Command::ReplaySupervision { report } => replay_supervision(report),
    }
}

fn run_runtime_suite(paths: SuitePaths) -> Outcome<()> {
    let SuitePaths { suite, out } = paths;
    let suite_value = crate::app::shared::io::read_preserves_file(&suite)?;
    let run = molten::worker_core::run_suite_value(&suite_value)?;
    super::io::write_service_runtime_run(&out, &suite_value, &run)?;
    println!(
        "service runtime run report={} suite={} lifecycle={} readiness={} out={}",
        run.report_ref,
        run.suite_ref,
        run.lifecycle_receipts.len(),
        run.readiness_assertions.len(),
        out.display()
    );
    Ok(())
}

fn run_two_service(out: FilePath) -> Outcome<()> {
    let suite_value = molten::worker_core::two_unit_suite_value()?;
    let run = molten::worker_core::run_suite_value(&suite_value)?;
    super::io::write_service_runtime_run(&out, &suite_value, &run)?;
    println!(
        "service runtime two-service report={} suite={} lifecycle={} readiness={} out={}",
        run.report_ref,
        run.suite_ref,
        run.lifecycle_receipts.len(),
        run.readiness_assertions.len(),
        out.display()
    );
    Ok(())
}

fn supervise_suite(paths: SuitePaths) -> Outcome<()> {
    let SuitePaths { suite, out } = paths;
    let suite_value = crate::app::shared::io::read_preserves_file(&suite)?;
    let run = molten::watchdog::run_supervision_suite_value(&suite_value)?;
    super::io::write_service_supervision_run(&out, &suite_value, &run)?;
    println!(
        "service supervision run report={} suite={} monitors={} cleanup={} out={}",
        run.report_ref,
        run.suite_ref,
        run.monitor_notifications.len(),
        run.cleanup_receipts.len(),
        out.display()
    );
    Ok(())
}

fn run_supervision_fixture(out: FilePath) -> Outcome<()> {
    let suite_value = molten::watchdog::supervision_fixture_suite_value()?;
    let run = molten::watchdog::run_supervision_suite_value(&suite_value)?;
    super::io::write_service_supervision_run(&out, &suite_value, &run)?;
    println!(
        "service supervision fixture report={} suite={} monitors={} cleanup={} out={}",
        run.report_ref,
        run.suite_ref,
        run.monitor_notifications.len(),
        run.cleanup_receipts.len(),
        out.display()
    );
    Ok(())
}

fn show_runtime(report: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&report)?;
    println!("{}", molten::worker_core::summary(&value)?);
    Ok(())
}

fn show_supervision(report: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&report)?;
    println!("{}", molten::watchdog::supervision_summary(&value)?);
    Ok(())
}

fn gate_supervision(report: FilePath, receipt_out: Option<FilePath>) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&report)?;
    let gate = molten::watchdog::gate_supervision_report(&value)?;
    let receipt = molten::codec::iovalue_from_packed(&gate.value)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "service supervision gate receipt", &receipt)?;
    println!(
        "service supervision gate {} report={} suite={} restart={} monitors={} cleanup={} diagnostics={}",
        gate.decision,
        gate.report_ref,
        gate.suite_ref,
        gate.restart_decision.as_deref().unwrap_or("none"),
        gate.monitor_count,
        gate.cleanup_count,
        gate.diagnostics.len()
    );
    Ok(())
}

fn replay_runtime(report: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&report)?;
    let replay = molten::worker_core::replay_report(&value)?;
    println!(
        "service runtime replay {} expected={} actual={}",
        replay.decision, replay.expected_report_ref, replay.actual_report_ref
    );
    Ok(())
}

fn replay_supervision(report: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&report)?;
    let replay = molten::watchdog::replay_supervision_report(&value)?;
    println!(
        "service supervision replay {} expected={} actual={}",
        replay.decision, replay.expected_report_ref, replay.actual_report_ref
    );
    Ok(())
}
