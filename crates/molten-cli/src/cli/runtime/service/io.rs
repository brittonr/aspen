type Outcome<T> = molten::failures::Result<T>;

pub(super) fn write_service_runtime_run(
    out: &std::path::Path,
    suite_value: &preserves::IOValue,
    run: &molten::worker_core::Run,
) -> Outcome<()> {
    std::fs::create_dir_all(out).map_err(molten::failures::Failure::from)?;
    crate::cli::shared::io::write_file(&out.join("suite.preserves"), &molten::codec::to_text(suite_value)?)?;
    crate::cli::shared::io::write_file(&out.join("report.preserves"), &molten::codec::to_text(&run.value)?)?;
    crate::cli::shared::io::write_file(&out.join("summary.txt"), &molten::worker_core::summary(&run.value)?)?;
    crate::cli::shared::io::write_indexed_values(out, "lifecycle", &run.lifecycle_receipts)?;
    crate::cli::shared::io::write_indexed_values(out, "status", &run.statuses)?;
    crate::cli::shared::io::write_indexed_values(out, "readiness", &run.readiness_assertions)?;
    crate::cli::shared::io::write_indexed_values(out, "replay-identity", &run.replay_identities)?;
    crate::cli::shared::io::write_indexed_values(out, "turn-context", &run.turn_contexts)
}

pub(super) fn write_service_supervision_run(
    out: &std::path::Path,
    suite_value: &preserves::IOValue,
    run: &molten::watchdog::ServiceSupervisionRun,
) -> Outcome<()> {
    std::fs::create_dir_all(out).map_err(molten::failures::Failure::from)?;
    crate::cli::shared::io::write_file(&out.join("suite.preserves"), &molten::codec::to_text(suite_value)?)?;
    let report = molten::codec::iovalue_from_packed(&run.value)?;
    crate::cli::shared::io::write_file(&out.join("report.preserves"), &molten::codec::to_text(&report)?)?;
    crate::cli::shared::io::write_file(
        &out.join("summary.txt"),
        &molten::watchdog::service_supervision_summary(&report)?,
    )?;
    crate::cli::shared::io::write_indexed_packed_values(out, "failure", &run.failure_markers)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "status", &run.statuses)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "lifecycle", &run.lifecycle_receipts)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "monitor-notification", &run.monitor_notifications)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "restart-decision", &run.restart_decisions)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "scheduled-demand", &run.scheduled_demands)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "cleanup", &run.cleanup_receipts)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "retraction", &run.retractions)?;
    crate::cli::shared::io::write_indexed_packed_values(out, "retention", &run.retention_inputs)
}
