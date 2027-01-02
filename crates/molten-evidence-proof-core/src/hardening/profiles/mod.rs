//! Nextest profile matrices: every required semantic profile partitioned, reproducible, and
//! producing canonical test-run evidence.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) mod catalog;

use super::model::*;
use super::vocabulary::*;
use crate::denial::*;

const NEXTEST_JUNIT_RELATIVE_PATH: &str = "junit.xml";
const NEXTEST_PARTITION_SELECTOR: &str = "test(";

// r[impl molten.testing.nextest_profiles.semantic_partitions]
// r[impl molten.testing.nextest_profiles.config_readback]
// r[impl molten.testing.nextest_profiles.deterministic_exclusion]
// r[impl molten.testing.nextest_profiles.positive_negative_coverage]
pub fn build_nextest_profile_matrix(input: &NextestProfileMatrixInput) -> Result<NextestProfileMatrix> {
    ensure_bound(input.profiles.len(), "nextest profiles")?;
    let mut diagnostics = Vec::with_capacity(input.profiles.len());
    let mut seen = alloc::collections::BTreeSet::new();
    for profile in &input.profiles {
        diagnostics.extend(validate_profile(profile)?);
        if !seen.insert(profile.profile_id.clone()) {
            diagnostics.push(format!("duplicate-profile:{}", profile.profile_id));
        }
    }
    diagnostics.extend(
        REQUIRED_SEMANTIC_PROFILES
            .iter()
            .filter(|required| !seen.contains(**required))
            .map(|required| format!("missing-profile:{required}")),
    );
    diagnostics.sort();
    diagnostics.dedup();
    let decision = decision_for(&diagnostics);
    let value = super::encode::nextest_profile_matrix_value(input, decision, &diagnostics)?;
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(seen.len() <= input.profiles.len());
    Ok(NextestProfileMatrix {
        decision: decision.to_owned(),
        diagnostics,
        matrix_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

pub(super) fn validate_semantic_profile_id(profile_id: &str) -> Result<()> {
    match profile_id {
        "fast-core"
        | "harness"
        | "cli"
        | "distributed-simulation"
        | "vm-platform"
        | "dogfood-soak"
        | "ci"
        | "deterministic"
        | "exploratory" => Ok(()),
        other => Err(KernelError::invalid(format!("unsupported semantic profile {other}"))),
    }
}

/// `unsupported-evidence-scope:{scope}` for a scope outside the reviewed vocabulary.
pub(super) fn scope_issue(scope: &str) -> Option<String> {
    let is_known = matches!(scope, "unit" | "property" | "cli" | "integration" | "vm" | "dogfood" | "exemption");
    (!is_known).then(|| format!("unsupported-evidence-scope:{scope}"))
}

/// The fallible field checks run first, in field order; every other finding is a diagnostic.
fn validate_profile(profile: &SemanticProfileInput) -> Result<Vec<String>> {
    validate_semantic_profile_id(&profile.profile_id)?;
    validate_text(molten_preserves_core::view::FieldLabel("profile command surface"), &profile.command_surface)?;
    let artifacts = &profile.expected_artifacts;
    artifacts.iter().try_for_each(|artifact| {
        validate_text(molten_preserves_core::view::FieldLabel("profile expected artifact"), artifact)
    })?;
    profile
        .caveats
        .iter()
        .try_for_each(|caveat| validate_text(molten_preserves_core::view::FieldLabel("profile caveat"), caveat))?;
    let partitions = &profile.excluded_partitions;
    partitions.iter().try_for_each(|partition| {
        validate_text(molten_preserves_core::view::FieldLabel("profile excluded partition"), partition)
    })?;
    let mut diagnostics = filter_diagnostics(profile);
    diagnostics.extend(policy_diagnostics(profile));
    diagnostics.extend(artifact_diagnostics(profile));
    diagnostics.extend(partition_diagnostics(profile));
    debug_assert!(!profile.profile_id.is_empty());
    debug_assert!(!profile.command_surface.trim().is_empty());
    Ok(diagnostics)
}

fn filter_diagnostics(profile: &SemanticProfileInput) -> Vec<String> {
    let id = &profile.profile_id;
    let filter = profile.filter_expression.trim();
    if filter.is_empty() {
        return vec![format!("missing-filter:{id}")];
    }
    let mut found = Vec::new();
    if REQUIRED_SEMANTIC_PROFILES.contains(&id.as_str()) {
        if filter == NEXTEST_ALL_FILTER {
            found.push(format!("unpartitioned-filter:{id}"));
        }
        if !filter.contains(NEXTEST_PARTITION_SELECTOR) {
            found.push(format!("missing-metadata-selector:{id}"));
        }
    }
    found
}

/// Evidence scope, retry policy, JUnit path, cost class and platform availability findings.
fn policy_diagnostics(profile: &SemanticProfileInput) -> Vec<String> {
    let id = &profile.profile_id;
    let retry = &profile.retry_policy;
    let cost = &profile.cost_class;
    let findings = [
        scope_issue(&profile.evidence_scope),
        (!matches!(retry.as_str(), "zero-retry" | "retry-diagnostic" | "retry-pass"))
            .then(|| format!("unsupported-retry-policy:{retry}")),
        junit_path_diagnostic(profile),
        (!matches!(cost.as_str(), "fast" | "moderate" | "expensive" | "platform" | "soak"))
            .then(|| format!("unsupported-cost-class:{cost}")),
        (profile.platform_required && !profile.platform_available)
            .then(|| format!("required-platform-unavailable:{id}")),
        (retry == "retry-pass" && id != "exploratory").then(|| format!("retry-pass-not-deterministic:{id}")),
    ];
    findings.into_iter().flatten().collect()
}

fn artifact_diagnostics(profile: &SemanticProfileInput) -> Vec<String> {
    let id = &profile.profile_id;
    let artifacts = &profile.expected_artifacts;
    let has = |expected: &str| artifacts.iter().any(|artifact| artifact == expected);
    let findings = [
        artifacts.is_empty().then(|| format!("missing-expected-artifacts:{id}")),
        (has(catalog::JUNIT_ARTIFACT) && !has(catalog::CANONICAL_TEST_RUN_ARTIFACT))
            .then(|| format!("junit-without-canonical-test-run:{id}")),
        (!has(catalog::PROFILE_METADATA_ARTIFACT)).then(|| format!("missing-profile-metadata-artifact:{id}")),
        (!has(catalog::FILTER_READBACK_ARTIFACT)).then(|| format!("missing-filter-readback-artifact:{id}")),
    ];
    findings.into_iter().flatten().collect()
}

/// Unsupported excluded partitions, and the exclusions a deterministic profile is missing.
fn partition_diagnostics(profile: &SemanticProfileInput) -> Vec<String> {
    let id = &profile.profile_id;
    let partitions = &profile.excluded_partitions;
    let is_deterministic =
        matches!(id.as_str(), "fast-core" | "harness" | "cli" | "distributed-simulation" | "deterministic");
    let unsupported = partitions
        .iter()
        .filter(|partition| !REQUIRED_DETERMINISTIC_EXCLUSIONS.contains(&partition.as_str()))
        .map(|partition| format!("unsupported-excluded-partition:{id}:{partition}"));
    let missing = REQUIRED_DETERMINISTIC_EXCLUSIONS
        .iter()
        .filter(|required| is_deterministic && !partitions.iter().any(|partition| partition == **required))
        .map(|required| format!("missing-deterministic-exclusion:{id}:{required}"));
    unsupported.chain(missing).collect()
}

fn junit_path_diagnostic(profile: &SemanticProfileInput) -> Option<String> {
    let path = profile.expected_junit_path.trim();
    if path.is_empty() {
        Some(format!("missing-junit-path:{}", profile.profile_id))
    } else if !path.ends_with(NEXTEST_JUNIT_RELATIVE_PATH) {
        Some(format!("unsupported-junit-path:{}", profile.profile_id))
    } else {
        None
    }
}
