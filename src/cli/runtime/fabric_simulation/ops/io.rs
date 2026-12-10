use super::*;

pub(super) fn validate_relative_artifact_path(path: &std::path::Path) -> molten::failures::Result<()> {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err(molten::failures::Failure::invalid_harness(
            "fabric-simulation artifact path must be non-empty and relative",
        ));
    }
    if path.components().any(|component| {
        matches!(
            component,
            std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)
        )
    }) {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation artifact path escapes output root: {}",
            path.display()
        )));
    }
    Ok(())
}

pub(super) fn write_artifacts(root: &std::path::Path, artifacts: &[PlannedArtifact]) -> molten::failures::Result<()> {
    std::fs::create_dir_all(root).map_err(molten::failures::Failure::from)?;
    for artifact in artifacts {
        let path = root.join(&artifact.relative_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
        }
        std::fs::write(path, artifact.content.as_bytes()).map_err(molten::failures::Failure::from)?;
    }
    Ok(())
}

pub(super) fn read_report(path: &std::path::Path) -> molten::failures::Result<preserves::IOValue> {
    let metadata = std::fs::metadata(path).map_err(molten::failures::Failure::from)?;
    if metadata.len() > MAX_REPORT_ARTIFACT_BYTES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric-simulation report is {} bytes; maximum is {MAX_REPORT_ARTIFACT_BYTES}",
            metadata.len()
        )));
    }
    let source = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    molten::codec::parse_text(&source)
}

/// Print the bounded protocol oracle status of a run report.
pub(super) fn print_protocol_status(protocol: &molten::fabric_simulation::ProtocolStatus) {
    println!(
        "fabric-simulation protocol verdict={} evidence={} projections={} gaps={} safety-pass={} safety-fail={} safety-incomplete={} safety-not-evaluated={} liveness-pass={} liveness-fail={} liveness-open={} novelty={} first-failure={}",
        protocol.verdict,
        protocol.evidence_ref,
        protocol.projections,
        protocol.gaps,
        protocol.safety_pass,
        protocol.safety_fail,
        protocol.safety_incomplete,
        protocol.safety_not_evaluated,
        protocol.liveness_pass,
        protocol.liveness_fail,
        protocol.liveness_open,
        protocol.novelty,
        protocol.first_failure.as_deref().unwrap_or("none"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_and_export_plans_are_bounded_relative_and_secret_free() {
        let fixture = molten::fabric_simulation::run_reference_fixture().expect("fixture");
        let run = plan_run_artifacts(&fixture).expect("run plan");
        let export = plan_export_artifacts(&fixture).expect("export plan");

        assert_eq!(run.len(), fixture.observations.len() + fixture.port_events.len() + RUN_FIXED_ARTIFACT_COUNT);
        assert_eq!(export.len(), EXPORT_ARTIFACT_COUNT);
        assert!(run.iter().all(|artifact| artifact.relative_path.is_relative()));
        assert!(run.iter().all(|artifact| !artifact.content.contains("private-key")));
        assert!(run.iter().any(|artifact| artifact.relative_path == std::path::Path::new("report.preserves")));
        assert!(run.iter().any(|artifact| artifact.relative_path == std::path::Path::new("bundle.preserves")));
    }

    #[test]
    fn artifact_plan_rejects_parent_escape_and_duplicate_paths() {
        let escape = validate_relative_artifact_path(std::path::Path::new("../escape.preserves"))
            .expect_err("parent escape must deny");
        let duplicate = vec![
            PlannedArtifact {
                relative_path: std::path::PathBuf::from("same.preserves"),
                content: "one".to_string(),
            },
            PlannedArtifact {
                relative_path: std::path::PathBuf::from("same.preserves"),
                content: "two".to_string(),
            },
        ];
        let duplicate_error = validate_artifact_plan(&duplicate).expect_err("duplicate path must deny");

        assert!(escape.to_string().contains("escapes output root"));
        assert!(duplicate_error.to_string().contains("duplicate fabric-simulation artifact path"));
    }

    #[test]
    fn shrink_plan_contains_valid_original_shrunk_and_receipt_artifacts() {
        let fixture = molten::fabric_simulation::run_reference_shrink_fixture().expect("shrink fixture");
        let plan = plan_shrink_artifacts(&fixture).expect("shrink plan");

        assert_eq!(plan.len(), SHRINK_ARTIFACT_COUNT);
        assert!(fixture.shrink.result.failure_preserved);
        assert!(fixture.shrink.result.removed_workload_steps > 0);
        assert!(
            plan.iter()
                .any(|artifact| artifact.relative_path == std::path::Path::new("original-world.preserves"))
        );
        assert!(plan.iter().any(|artifact| artifact.relative_path == std::path::Path::new("shrunk-world.preserves")));
        assert!(plan.iter().any(|artifact| artifact.relative_path == std::path::Path::new("shrink.preserves")));
    }
}
