pub(super) fn compute_report_hash(
    report: &super::ShadowCohortPlaybackReport,
) -> Result<String, super::ShadowCohortError> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::CLUSTER_PRE_CANARY_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "schema_version", report.schema_version.as_bytes())?;
    update_field(&mut hasher, "target_world_commit_digest", report.target_world_commit_digest.as_bytes())?;
    update_field(&mut hasher, "executable_extent_digest", report.shadow_runtime.executable_extent_digest.as_bytes())?;
    update_field(&mut hasher, "spacewasm_module_digest", report.shadow_runtime.spacewasm_module_digest.as_bytes())?;
    update_field(&mut hasher, "wasm_policy_digest", report.shadow_runtime.wasm_policy_digest.as_bytes())?;
    update_field(&mut hasher, "catalog_upgrade_digest", report.shadow_runtime.catalog_upgrade_digest.as_bytes())?;
    let node_count = u64::try_from(report.node_count)
        .map_err(|_| super::ShadowCohortError::LengthOverflow { field: "node_count" })?;
    update_u64(&mut hasher, "node_count", node_count)?;
    for node_id in &report.node_ids {
        update_field(&mut hasher, "node_id", node_id.as_bytes())?;
    }
    update_u64(&mut hasher, "total_events_replayed", report.total_events_replayed)?;
    update_u64(&mut hasher, "worst_p99_latency_us", report.worst_p99_latency_us)?;
    update_u64(&mut hasher, "worst_error_rate_ppm", report.worst_error_rate_ppm)?;
    update_u64(&mut hasher, "min_observed_availability_ppm", report.min_observed_availability_ppm)?;
    update_u64(&mut hasher, "linearizability_violations", report.linearizability_violations)?;
    update_u64(&mut hasher, "canary_rollout_admitted", u64::from(report.canary_rollout_admitted))?;
    let digest = hasher.finalize().to_hex().to_string();
    debug_assert_eq!(digest.len(), 64);
    debug_assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    Ok(digest)
}

fn update_field(
    hasher: &mut blake3::Hasher,
    label: &'static str,
    value: &[u8],
) -> Result<(), super::ShadowCohortError> {
    let label_len =
        u64::try_from(label.len()).map_err(|_| super::ShadowCohortError::LengthOverflow { field: label })?;
    hasher.update(&label_len.to_le_bytes());
    hasher.update(label.as_bytes());
    let val_len = u64::try_from(value.len()).map_err(|_| super::ShadowCohortError::LengthOverflow { field: label })?;
    hasher.update(&val_len.to_le_bytes());
    hasher.update(value);
    Ok(())
}

fn update_u64(hasher: &mut blake3::Hasher, label: &'static str, value: u64) -> Result<(), super::ShadowCohortError> {
    update_field(hasher, label, &value.to_le_bytes())
}

/// Fail-closed verification of a [`ShadowCohortPlaybackReport`].
///
/// # Errors
/// Returns [`ShadowCohortError`] on schema drift, insufficient nodes, or digest tampering.
pub fn verify_shadow_cohort_report(report: &super::ShadowCohortPlaybackReport) -> Result<(), super::ShadowCohortError> {
    if report.schema_version != super::CLUSTER_PRE_CANARY_SCHEMA_V1 {
        return Err(super::ShadowCohortError::UnsupportedSchema {
            schema_version: report.schema_version.clone(),
        });
    }
    super::model::validate_hex_64(super::model::HexField {
        field: "target_world_commit_digest",
        value: &report.target_world_commit_digest,
    })?;
    report.shadow_runtime.validate()?;
    super::model::validate_hex_64(super::model::HexField {
        field: "report_digest",
        value: &report.report_digest,
    })?;
    if report.node_count < super::MIN_CANARY_CLUSTER_NODES || report.node_ids.len() != report.node_count {
        return Err(super::ShadowCohortError::InsufficientClusterNodes {
            required: super::MIN_CANARY_CLUSTER_NODES,
            observed: report.node_ids.len(),
        });
    }
    let recomputed = compute_report_hash(report)?;
    if report.report_digest != recomputed {
        return Err(super::ShadowCohortError::ReportDigestMismatch {
            expected: report.report_digest.clone(),
            actual: recomputed,
        });
    }
    debug_assert_eq!(report.report_digest, recomputed);
    debug_assert_eq!(report.node_ids.len(), report.node_count);
    Ok(())
}
