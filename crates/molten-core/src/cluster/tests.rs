use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn reference(label: &str) -> String {
    const HEX_RADIX: u8 = 16;
    let digit = label.bytes().fold(0_u8, u8::wrapping_add) % HEX_RADIX;
    let hex = format!("{digit:x}");
    format!("{BLAKE3_CONTENT_REF_PREFIX}{}", hex.repeat(BLAKE3_HEX_LENGTH))
}

fn complete_entries() -> Vec<RunArtifactIndexEntry> {
    let mut entries = REQUIRED_CLUSTER_RUN_ARTIFACT_KINDS
        .iter()
        .enumerate()
        .map(|(index, kind)| RunArtifactIndexEntry {
            relative_path: format!("artifacts/{index:02}-{kind}.preserves"),
            artifact_kind: (*kind).to_string(),
            expected_ref: reference(kind),
            format: ARTIFACT_FORMAT_PRESERVES.to_string(),
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    entries
}

fn matching_observations(entries: &[RunArtifactIndexEntry]) -> Vec<RunArtifactObservation> {
    entries
        .iter()
        .map(|entry| RunArtifactObservation {
            relative_path: entry.relative_path.clone(),
            artifact_kind: entry.artifact_kind.clone(),
            observed_ref: Some(entry.expected_ref.clone()),
            format: entry.format.clone(),
            canonical: true,
            pass_eligible: true,
        })
        .collect()
}

#[test]
fn complete_canonical_run_directory_passes_offline_assessment() {
    // r[verify molten.testing.receipt_first_cluster_harness.run_artifact_directory]
    let entries = complete_entries();
    let assessment = assess_run_directory(&entries, &matching_observations(&entries));

    assert_eq!(assessment.decision, RUN_DIRECTORY_PASS);
    assert!(assessment.diagnostics.is_empty());
    assert!(assessment.first_divergence.is_none());
}

#[test]
fn tamper_missing_kind_and_deny_artifact_report_first_divergence() {
    // r[verify molten.testing.receipt_first_cluster_harness.run_artifact_directory]
    // r[verify molten.testing.receipt_first_cluster_harness.failure_triage]
    let mut entries = complete_entries();
    entries.remove(0);
    let mut observations = matching_observations(&entries);
    observations[0].observed_ref = Some(reference("tampered"));
    observations[0].pass_eligible = false;
    let assessment = assess_run_directory(&entries, &observations);

    assert_eq!(assessment.decision, RUN_DIRECTORY_DENY);
    assert!(assessment.diagnostics.iter().any(|item| item.contains("missing-required-kind")));
    assert!(assessment.diagnostics.iter().any(|item| item.contains("content-ref-mismatch")));
    assert!(assessment.diagnostics.iter().any(|item| item.contains("artifact-not-pass-eligible")));
    let divergence = assessment.first_divergence.expect("first divergence");
    assert!(divergence.diagnostic_only);
    assert_eq!(divergence.reason, format!("cluster-run-content-ref-mismatch:{}", entries[0].relative_path));
}

#[test]
fn unsafe_paths_and_unexpected_observations_are_denied() {
    // r[verify molten.testing.receipt_first_cluster_harness.run_artifact_directory]
    let mut entries = complete_entries();
    entries[0].relative_path = "../escape.preserves".to_string();
    entries.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    let mut observations = matching_observations(&entries);
    observations.push(RunArtifactObservation {
        relative_path: "extra.preserves".to_string(),
        artifact_kind: "unexpected".to_string(),
        observed_ref: Some(reference("unexpected")),
        format: ARTIFACT_FORMAT_PRESERVES.to_string(),
        canonical: true,
        pass_eligible: true,
    });
    let assessment = assess_run_directory(&entries, &observations);

    assert_eq!(assessment.decision, RUN_DIRECTORY_DENY);
    assert!(assessment.diagnostics.iter().any(|item| item.contains("unsafe-relative-path")));
    assert!(assessment.diagnostics.iter().any(|item| item.contains("unexpected-artifact")));
}

#[test]
fn first_divergence_follows_observation_then_index_then_kind_then_extra_order() {
    // r[verify molten.testing.receipt_first_cluster_harness.failure_triage]
    let entries = complete_entries();
    let mut observations = matching_observations(&entries);
    observations.push(observations[0].clone());
    let assessment = assess_run_directory(&entries, &observations);
    assert_eq!(
        assessment.first_divergence,
        Some(FirstDivergence {
            relative_path: entries[0].relative_path.clone(),
            artifact_kind: entries[0].artifact_kind.clone(),
            expected: "one-observation".to_string(),
            observed: "duplicate-observation".to_string(),
            reason: format!("cluster-run-duplicate-observation:{}", entries[0].relative_path),
            diagnostic_only: true,
        })
    );

    let observations = matching_observations(&entries);
    let indexed = entries[1..].to_vec();
    let assessment = assess_run_directory(&indexed, &observations);
    assert_eq!(assessment.diagnostics, vec![
        format!("cluster-run-missing-required-kind:{}", entries[0].artifact_kind),
        format!("cluster-run-unexpected-artifact:{}", entries[0].relative_path),
    ]);
    assert_eq!(
        assessment.first_divergence,
        Some(FirstDivergence {
            relative_path: "<index>".to_string(),
            artifact_kind: entries[0].artifact_kind.clone(),
            expected: "present".to_string(),
            observed: "missing".to_string(),
            reason: format!("cluster-run-missing-required-kind:{}", entries[0].artifact_kind),
            diagnostic_only: true,
        })
    );

    let mut observations = matching_observations(&entries);
    observations.push(RunArtifactObservation {
        relative_path: "zz-extra.preserves".to_string(),
        artifact_kind: "unexpected".to_string(),
        observed_ref: None,
        format: ARTIFACT_FORMAT_TEXT.to_string(),
        canonical: true,
        pass_eligible: true,
    });
    let assessment = assess_run_directory(&entries, &observations);
    assert_eq!(
        assessment.first_divergence,
        Some(FirstDivergence {
            relative_path: "zz-extra.preserves".to_string(),
            artifact_kind: "unexpected".to_string(),
            expected: "absent".to_string(),
            observed: "unreadable".to_string(),
            reason: "cluster-run-unexpected-artifact:zz-extra.preserves".to_string(),
            diagnostic_only: true,
        })
    );
}
