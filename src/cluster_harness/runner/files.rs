use super::*;

pub(super) const FIXTURE_METADATA_FILE: &str = "fixture-metadata.preserves";
pub(super) const COMMAND_PLAN_FILE: &str = "command-plan.preserves";
pub(super) const LOCAL_PLAN_FILE: &str = "derived-plan.preserves";
pub(super) const LOCAL_EXECUTABLE_RUN_FILE: &str = "local-executable-run.preserves";
pub(super) const LIFECYCLE_FILE: &str = "cluster-lifecycle-receipt.preserves";
pub(super) const DRIFT_SUMMARY_FILE: &str = "drift-summary.preserves";
pub(super) const CLEANUP_FILE: &str = "cleanup-receipt.preserves";
pub(super) const PARENT_RUN_FILE: &str = "cluster-run-receipt.preserves";
pub(super) const TEXT_ARTIFACT_DOMAIN: &str = "molten.testing.cluster-harness-text-artifact.v1";
pub(super) const FIXTURE_DOMAIN: &str = "molten.testing.cluster-harness-fixture.v1";
pub(super) const COMMAND_PROFILE_DOMAIN: &str = "molten.testing.cluster-harness-command-profile.v1";
pub(super) const EXPECTED_ARTIFACT_DOMAIN: &str = "molten.testing.cluster-harness-expected-artifact.v1";
pub(super) const CLEANUP_POLICY: &str = "cleanup-required";
pub(super) const TICKET_STATUS_CURRENT: &str = "current";
pub(super) const WORKFLOW_ID: &str = "receipt-first-cluster-harness";
pub(super) const WORKFLOW_MAX_REQUESTS: &str = "1";

pub(super) fn collect_run_files(root: &std::path::Path) -> crate::failures::Result<Vec<String>> {
    let mut files = Vec::new();
    collect_run_files_from(root, root, &mut files)?;
    files.sort();
    Ok(files)
}

pub(super) fn collect_run_files_from(
    root: &std::path::Path,
    current: &std::path::Path,
    files: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<()> {
    let mut pending = vec![current.to_path_buf()];
    while let Some(next) = pending.pop() {
        if next.is_dir() {
            for entry in std::fs::read_dir(&next).map_err(crate::failures::Failure::from)? {
                let entry = entry.map_err(crate::failures::Failure::from)?;
                let file_type = entry.file_type().map_err(crate::failures::Failure::from)?;
                if file_type.is_dir() {
                    pending.push(entry.path());
                } else if file_type.is_file() || file_type.is_symlink() {
                    let relative = entry
                        .path()
                        .strip_prefix(root)
                        .map_err(|_| crate::failures::Failure::invalid_harness("cluster run file escaped root"))?
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/");
                    files.push_item(relative);
                }
            }
        }
    }
    debug_assert!(pending.is_empty());
    debug_assert!(!root.as_os_str().is_empty());
    Ok(())
}

pub(super) fn allowed_unindexed_file(relative_path: &str) -> bool {
    matches!(
        relative_path,
        RUN_INDEX_FILE | VERIFICATION_FILE | FAILURE_BUNDLE_FILE | FAILURE_BUNDLE_VERIFICATION_FILE
    )
}

pub(super) struct CompanionDiagnostic<'a> {
    pub(super) diagnostic: &'a str,
    pub(super) observed: &'a str,
}

pub(super) fn add_verification_companion_diagnostic(
    assessment: &mut molten_core::cluster_harness::RunDirectoryAssessment,
    finding: CompanionDiagnostic<'_>,
) {
    assessment.decision = molten_core::cluster_harness::RUN_DIRECTORY_DENY.to_string();
    assessment.diagnostics.push(finding.diagnostic.to_string());
    assessment.diagnostics.sort();
    assessment.diagnostics.dedup();
    assessment.first_divergence = Some(molten_core::cluster_harness::FirstDivergence {
        relative_path: VERIFICATION_FILE.to_string(),
        artifact_kind: VERIFICATION_KIND.to_string(),
        expected: "matching-verification-receipt".to_string(),
        observed: finding.observed.to_string(),
        reason: finding.diagnostic.to_string(),
        diagnostic_only: true,
    });
}

pub(super) fn write_preserves_path(path: &std::path::Path, value: &IoValue) -> crate::failures::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
    }
    std::fs::write(path, crate::codec::to_text(value)?).map_err(crate::failures::Failure::from)
}

pub(super) fn read_preserves_path(path: &std::path::Path) -> crate::failures::Result<IoValue> {
    if !is_regular_file_without_symlink(path) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected regular non-symlink Preserves file at {}",
            path.display()
        )));
    }
    let text = std::fs::read_to_string(path).map_err(crate::failures::Failure::from)?;
    crate::codec::parse_text(&text)
}

pub(super) fn is_regular_file_without_symlink(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_type().is_file() && !metadata.file_type().is_symlink())
}

/// Upper bound on the operator-selected startup source trust record.
pub(super) const MAX_SOURCE_TRUST_BYTES: u64 = 16_384;

/// Installs the operator-selected startup source trust in every initialized node root. Startup
/// admission, not the harness, authenticates the selection; without it every start is denied.
pub(super) fn provision_source_trust(
    input: &ExecutionInput,
    plan: &crate::cluster::Plan,
) -> crate::failures::Result<()> {
    let Some(path) = &input.source_trust else { return Ok(()) };
    if !is_regular_file_without_symlink(path) {
        return Err(crate::failures::Failure::invalid_harness("source trust must be a regular non-symlink file"));
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(
            std::fs::File::open(path).map_err(crate::failures::Failure::from)?,
            MAX_SOURCE_TRUST_BYTES + 1,
        ),
        &mut bytes,
    )
    .map_err(crate::failures::Failure::from)?;
    if bytes.len() as u64 > MAX_SOURCE_TRUST_BYTES {
        return Err(crate::failures::Failure::invalid_harness("source trust exceeds its byte bound"));
    }
    debug_assert!(bytes.len() as u64 <= MAX_SOURCE_TRUST_BYTES);
    debug_assert!(!plan.nodes.is_empty());
    let trust_path = crate::node_state::RelativePath::parse("source-gate-trust.json")?;
    for node in &plan.nodes {
        crate::node_state::DirectoryRoot::open_existing(&node.state_root)?.write_new(&trust_path, &bytes)?;
    }
    Ok(())
}
