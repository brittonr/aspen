type Outcome<T> = molten::failures::Result<T>;
type PackedValue = molten_preserves_core::model::PackedValue;

pub(super) fn write_fixture(
    out: &std::path::Path,
    runtime: &molten::quorum::ControlRegistryRuntime,
    read_receipt: &PackedValue,
    snapshot: &PackedValue,
    recovery: &PackedValue,
) -> Outcome<()> {
    std::fs::create_dir_all(out).map_err(molten::failures::Failure::from)?;
    crate::app::shared::io::write_file(
        &out.join("manifest.preserves"),
        &crate::app::shared::io::packed_text(&runtime.manifest.value)?,
    )?;
    crate::app::shared::io::write_file(
        &out.join("state.preserves"),
        &crate::app::shared::io::packed_text(&runtime.state.value)?,
    )?;
    crate::app::shared::io::write_file(
        &out.join("read-receipt.preserves"),
        &crate::app::shared::io::packed_text(read_receipt)?,
    )?;
    crate::app::shared::io::write_file(
        &out.join("snapshot.preserves"),
        &crate::app::shared::io::packed_text(snapshot)?,
    )?;
    crate::app::shared::io::write_file(
        &out.join("recovery-receipt.preserves"),
        &crate::app::shared::io::packed_text(recovery)?,
    )?;
    crate::app::shared::io::write_file(&out.join("summary.txt"), &molten::quorum::control_registry_summary(runtime))?;
    debug_assert!(!runtime.manifest.manifest_ref.is_empty(), "raft fixture manifest ref must be non-empty");
    debug_assert!(out.join("manifest.preserves").exists(), "manifest.preserves must exist after write");
    crate::app::shared::io::write_indexed_packed_values(
        out,
        "log-entry",
        &runtime.log_entries.iter().map(|entry| entry.value.clone()).collect::<Vec<_>>(),
    )?;
    crate::app::shared::io::write_indexed_packed_values(
        out,
        "commit-receipt",
        &runtime.commit_receipts.iter().map(|receipt| receipt.value.clone()).collect::<Vec<_>>(),
    )?;
    crate::app::shared::io::write_indexed_packed_values(
        out,
        "registry-receipt",
        &runtime.registry_receipts.iter().map(|receipt| receipt.value.clone()).collect::<Vec<_>>(),
    )?;
    crate::app::shared::io::write_indexed_packed_values(
        out,
        "predicate-receipt",
        &runtime.predicate_receipts.iter().map(|receipt| receipt.value.clone()).collect::<Vec<_>>(),
    )
}

pub(super) fn artifact_summary(io_value: &preserves::IOValue) -> Outcome<String> {
    match molten::journal::artifact_kind(io_value) {
        "control-registry-state" => {
            let state = molten::quorum::parse_control_registry_state(&molten::codec::packed_from_iovalue(io_value)?)?;
            Ok(format!(
                "control registry state ref={} entries={} sessions={}",
                state.state_ref,
                state.entries.len(),
                state.client_sessions.len()
            ))
        }
        "raft-group-manifest" => {
            let manifest = molten::quorum::parse_raft_group_manifest(&molten::codec::packed_from_iovalue(io_value)?)?;
            Ok(format!(
                "raft group manifest ref={} group={} profile={} version={} production={} members={} read_modes={} placement={} caveats={}",
                manifest.manifest_ref,
                manifest.group_id,
                manifest.algorithm_profile,
                manifest.admitted_profile_version,
                manifest.production_status,
                manifest.members.len(),
                manifest.read_consistency_support.join(","),
                manifest.placement_ref.as_deref().unwrap_or("none"),
                manifest.fault_model_caveats.join(",")
            ))
        }
        "consensus-placement-report" => {
            let report =
                molten::quorum::parse_consensus_placement_report(&molten::codec::packed_from_iovalue(io_value)?)?;
            Ok(format!(
                "consensus placement decision={} group={} members={} diagnostics={}",
                report.decision,
                report.group_id,
                report.admitted_members.len(),
                report.diagnostics.join(";")
            ))
        }
        "consensus-non-claim-receipt" => {
            let receipt =
                molten::quorum::parse_consensus_claim_boundary_receipt(&molten::codec::packed_from_iovalue(io_value)?)?;
            Ok(format!(
                "consensus non-claim decision={} claim={} diagnostics={}",
                receipt.decision,
                receipt.claim,
                receipt.diagnostics.join(";")
            ))
        }
        "consensus-simulation-receipt" => {
            let receipt =
                molten::quorum::parse_consensus_simulation_receipt(&molten::codec::packed_from_iovalue(io_value)?)?;
            Ok(format!(
                "consensus simulation decision={} scenario={} final_state={} diagnostics={}",
                receipt.decision,
                receipt.scenario,
                receipt.final_state_ref.as_deref().unwrap_or("none"),
                receipt.diagnostics.join(";")
            ))
        }
        kind => Ok(format!("raft artifact kind={} ref={}", kind, molten::codec::canonical_hash(io_value)?)),
    }
}
