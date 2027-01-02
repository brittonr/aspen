use super::*;

const ARTIFACT_INDEX_WIDTH: usize = 4;
pub(super) const RUN_FIXED_ARTIFACT_COUNT: usize = 6;
pub(super) const EXPORT_ARTIFACT_COUNT: usize = 6;
pub(super) const SHRINK_ARTIFACT_COUNT: usize = 3;
pub(super) const MAX_ARTIFACTS: usize = 4_096;
pub(super) const MAX_REPORT_ARTIFACT_BYTES: u64 = 1_048_576;
pub(super) const MAX_ARTIFACT_CONTENT_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PlannedArtifact {
    pub(super) relative_path: std::path::PathBuf,
    pub(super) content: String,
}

pub(in super::super) fn preflight() -> molten::failures::Result<()> {
    let world = molten::fabric_simulation::build_reference_simulated_world()?;
    println!(
        "fabric-simulation preflight ok world={} nodes={} ports={} workload={} faults={} profile={}",
        world.world_ref,
        world.admitted.manifest.nodes.len(),
        world.admitted.manifest.port_profiles.len(),
        world.admitted.manifest.workload.len(),
        world.admitted.manifest.faults.len(),
        world.admitted.manifest.claim_profile.as_str(),
    );
    Ok(())
}

pub(in super::super) fn run(out: std::path::PathBuf) -> molten::failures::Result<()> {
    let fixture = molten::fabric_simulation::run_reference_fixture()?;
    let plan = plan_run_artifacts(&fixture)?;
    write_artifacts(&out, &plan)?;
    println!(
        "fabric-simulation run ok world={} run={} bundle={} choices={} events={} invariants={} decision={} out={}",
        fixture.world.world_ref,
        fixture.run.run_ref,
        fixture.bundle.bundle_ref,
        fixture.run.summary.choice_records.len(),
        fixture.observations.len(),
        fixture.run.summary.invariant_results.len(),
        fixture.run.summary.decision.as_str(),
        out.display(),
    );
    Ok(())
}

pub(in super::super) fn replay(report: std::path::PathBuf) -> molten::failures::Result<()> {
    let value = read_report(&report)?;
    let expected = molten::fabric_simulation::parse_run_readback(&value)?;
    let replay = molten::fabric_simulation::run_reference_fixture()?;
    if expected.world_ref != replay.world.world_ref {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation replay world mismatch: expected={} actual={}",
            expected.world_ref, replay.world.world_ref
        )));
    }
    if expected.run_ref != replay.run.run_ref {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation replay diverged: expected={} actual={}",
            expected.run_ref, replay.run.run_ref
        )));
    }
    debug_assert_eq!(expected.world_ref, replay.world.world_ref, "replayed world_ref must match");
    debug_assert_eq!(expected.run_ref, replay.run.run_ref, "replayed run_ref must match");
    println!(
        "fabric-simulation replay ok world={} run={} choices={} events={} decision={}",
        replay.world.world_ref,
        replay.run.run_ref,
        replay.run.summary.choice_records.len(),
        replay.observations.len(),
        replay.run.summary.decision.as_str(),
    );
    Ok(())
}

pub(in super::super) fn shrink(out: std::path::PathBuf) -> molten::failures::Result<()> {
    let fixture = molten::fabric_simulation::run_reference_shrink_fixture()?;
    let plan = plan_shrink_artifacts(&fixture)?;
    write_artifacts(&out, &plan)?;
    println!(
        "fabric-simulation shrink ok original={} shrunk={} receipt={} attempts={} removed-workload={} failure-preserved={} out={}",
        fixture.original_world.world_ref,
        fixture.shrunk_world.world_ref,
        fixture.shrink.shrink_ref,
        fixture.shrink.result.attempts,
        fixture.shrink.result.removed_workload_steps,
        fixture.shrink.result.failure_preserved,
        out.display(),
    );
    Ok(())
}

pub(in super::super) fn inspect(report: std::path::PathBuf) -> molten::failures::Result<()> {
    let value = read_report(&report)?;
    let readback = molten::fabric_simulation::parse_run_readback(&value)?;
    debug_assert!(!readback.world_ref.is_empty(), "readback world_ref must be non-empty");
    debug_assert!(!readback.run_ref.is_empty(), "readback run_ref must be non-empty");
    println!(
        "fabric-simulation report ok profile={} decision={} world={} choices={} events={} invariants={} resources={} virtual-ticks={} final-states={} divergence={} run={}",
        readback.profile,
        readback.decision,
        readback.world_ref,
        readback.choice_count,
        readback.event_count,
        readback.invariant_count,
        readback.resource_units,
        readback.virtual_ticks,
        readback.final_state_refs.len(),
        readback.first_divergence.as_deref().unwrap_or("none"),
        readback.run_ref,
    );
    print_protocol_status(&readback.protocol);
    Ok(())
}

pub(in super::super) fn export(out: std::path::PathBuf) -> molten::failures::Result<()> {
    let fixture = molten::fabric_simulation::run_reference_fixture()?;
    let plan = plan_export_artifacts(&fixture)?;
    write_artifacts(&out, &plan)?;
    println!(
        "fabric-simulation export ok world={} run={} bundle={} differential={} execution-differential={} differential-evidence={} artifacts={} out={}",
        fixture.world.world_ref,
        fixture.run.run_ref,
        fixture.bundle.bundle_ref,
        fixture.differential.report_ref,
        fixture.execution_differential.report_ref,
        fixture.differential_evidence.evidence_ref,
        plan.len(),
        out.display(),
    );
    Ok(())
}

pub(super) fn plan_run_artifacts(
    fixture: &molten::fabric_simulation::ReferenceFixtureRun,
) -> molten::failures::Result<Vec<PlannedArtifact>> {
    let artifact_count = fixture
        .observations
        .len()
        .checked_add(fixture.port_events.len())
        .and_then(|count| count.checked_add(RUN_FIXED_ARTIFACT_COUNT))
        .ok_or_else(|| molten::failures::Failure::invalid_harness("fabric-simulation artifact count overflow"))?;
    if artifact_count > MAX_ARTIFACTS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation artifact count {artifact_count} exceeds {MAX_ARTIFACTS}"
        )));
    }
    let mut artifacts = vec![
        planned("world.preserves", &fixture.world.value)?,
        planned("report.preserves", &fixture.run.value)?,
        planned("bundle.preserves", &fixture.bundle.value)?,
        planned("differential.preserves", &fixture.differential.value)?,
        planned("execution-differential.preserves", &fixture.execution_differential.value)?,
        planned("differential-evidence.preserves", &fixture.differential_evidence.value)?,
    ];
    for (index, observation) in fixture.observations.iter().enumerate() {
        let path = format!("observations/{index:0width$}.preserves", width = ARTIFACT_INDEX_WIDTH);
        artifacts.push(planned(path, &observation.value)?);
    }
    for (index, event) in fixture.port_events.iter().enumerate() {
        let path =
            format!("port-events/{index:0width$}-{}.preserves", event.class.as_str(), width = ARTIFACT_INDEX_WIDTH);
        artifacts.push(planned(path, &event.value)?);
    }
    validate_artifact_plan(&artifacts)?;
    debug_assert_eq!(artifacts.len(), artifact_count, "planned artifact count must match computed total");
    debug_assert!(artifacts.len() <= MAX_ARTIFACTS, "planned artifacts must stay within MAX_ARTIFACTS");
    Ok(artifacts)
}

pub(super) fn plan_export_artifacts(
    fixture: &molten::fabric_simulation::ReferenceFixtureRun,
) -> molten::failures::Result<Vec<PlannedArtifact>> {
    let artifacts = vec![
        planned("world.preserves", &fixture.world.value)?,
        planned("report.preserves", &fixture.run.value)?,
        planned("bundle.preserves", &fixture.bundle.value)?,
        planned("differential.preserves", &fixture.differential.value)?,
        planned("execution-differential.preserves", &fixture.execution_differential.value)?,
        planned("differential-evidence.preserves", &fixture.differential_evidence.value)?,
    ];
    if artifacts.len() != EXPORT_ARTIFACT_COUNT {
        return Err(molten::failures::Failure::invalid_harness("fabric-simulation export artifact count drifted"));
    }
    validate_artifact_plan(&artifacts)?;
    Ok(artifacts)
}

pub(super) fn plan_shrink_artifacts(
    fixture: &molten::fabric_simulation::ReferenceShrinkFixture,
) -> molten::failures::Result<Vec<PlannedArtifact>> {
    let artifacts = vec![
        planned("original-world.preserves", &fixture.original_world.value)?,
        planned("shrunk-world.preserves", &fixture.shrunk_world.value)?,
        planned("shrink.preserves", &fixture.shrink.value)?,
    ];
    if artifacts.len() != SHRINK_ARTIFACT_COUNT {
        return Err(molten::failures::Failure::invalid_harness("fabric-simulation shrink artifact count drifted"));
    }
    validate_artifact_plan(&artifacts)?;
    Ok(artifacts)
}

fn planned(
    path: impl Into<std::path::PathBuf>,
    value: &preserves::IOValue,
) -> molten::failures::Result<PlannedArtifact> {
    let content = molten::codec::to_text(value)?;
    if content.len() > MAX_ARTIFACT_CONTENT_BYTES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation artifact is {} bytes; maximum is {MAX_ARTIFACT_CONTENT_BYTES}",
            content.len()
        )));
    }
    Ok(PlannedArtifact {
        relative_path: path.into(),
        content,
    })
}

pub(super) fn validate_artifact_plan(artifacts: &[PlannedArtifact]) -> molten::failures::Result<()> {
    if artifacts.len() > MAX_ARTIFACTS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation artifact plan exceeds {MAX_ARTIFACTS} entries"
        )));
    }
    let mut paths = std::collections::BTreeSet::new();
    for artifact in artifacts {
        validate_relative_artifact_path(&artifact.relative_path)?;
        if !paths.insert(artifact.relative_path.clone()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "duplicate fabric-simulation artifact path {}",
                artifact.relative_path.display()
            )));
        }
    }
    Ok(())
}
