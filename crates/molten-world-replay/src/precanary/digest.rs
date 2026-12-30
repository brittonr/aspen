use super::CLUSTER_PRE_CANARY_DOMAIN_V1;
use super::ClusterPreCanaryError;
use super::ClusterPreCanaryReplayReport;

pub(super) fn compute_report_digest(report: &ClusterPreCanaryReplayReport) -> Result<String, ClusterPreCanaryError> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CLUSTER_PRE_CANARY_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "schema_version", report.schema_version.as_bytes())?;
    update_field(&mut hasher, "target_world_commit_digest", report.target_world_commit_digest.as_bytes())?;
    update_field(&mut hasher, "executable_extent_digest", report.shadow_runtime.executable_extent_digest.as_bytes())?;
    update_field(&mut hasher, "spacewasm_module_digest", report.shadow_runtime.spacewasm_module_digest.as_bytes())?;
    update_field(&mut hasher, "wasm_policy_digest", report.shadow_runtime.wasm_policy_digest.as_bytes())?;
    update_field(&mut hasher, "catalog_upgrade_digest", report.shadow_runtime.catalog_upgrade_digest.as_bytes())?;
    let node_count =
        u64::try_from(report.node_count).map_err(|_| ClusterPreCanaryError::LengthOverflow { field: "node_count" })?;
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
    Ok(hasher.finalize().to_hex().to_string())
}

fn update_field(hasher: &mut blake3::Hasher, label: &'static str, value: &[u8]) -> Result<(), ClusterPreCanaryError> {
    let label_len = u64::try_from(label.len()).map_err(|_| ClusterPreCanaryError::LengthOverflow { field: label })?;
    hasher.update(&label_len.to_le_bytes());
    hasher.update(label.as_bytes());
    let val_len = u64::try_from(value.len()).map_err(|_| ClusterPreCanaryError::LengthOverflow { field: label })?;
    hasher.update(&val_len.to_le_bytes());
    hasher.update(value);
    Ok(())
}

fn update_u64(hasher: &mut blake3::Hasher, label: &'static str, value: u64) -> Result<(), ClusterPreCanaryError> {
    update_field(hasher, label, &value.to_le_bytes())
}
