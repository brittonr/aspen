use crate::suite::support::*;

#[test]
fn compute_serve_once_writes_valid_kiln_compatible_offer_file() -> CliResult<()> {
    let dir = temp_dir("compute-serve-once")?;
    let offer_path = dir.join("compute-offer.v1.json");

    let output = molten_cmd().args(["compute", "serve", "--once", "--offer-path"]).arg(&offer_path).output()?;
    assert_success(&output, "molten compute serve --once");

    let summary: serde_json::Value = serde_json::from_str(&stdout(&output))?;
    assert_eq!(summary["schema"], "molten.compute.offer.v1");
    assert_eq!(summary["ticks_completed"], 1);
    assert_eq!(summary["revision"], 1);
    assert_eq!(summary["topology_generation"], 1);
    assert!(summary["observed_at_ms"].as_u64().unwrap_or(0) > 0);
    let bytes_written = summary["bytes_written"].as_u64().unwrap_or(0);
    assert!((1..=65_536).contains(&bytes_written));

    let meta = std::fs::symlink_metadata(&offer_path)?;
    assert!(meta.is_file());
    assert!(!meta.file_type().is_symlink());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(meta.permissions().mode() & 0o777, 0o644);
    }

    let raw = std::fs::read(&offer_path)?;
    assert!(raw.len() <= 65_536);
    let offer: serde_json::Value = serde_json::from_slice(&raw)?;
    let obj = offer.as_object().ok_or("offer must be JSON object")?;
    let actual_keys: std::collections::BTreeSet<&str> = obj.keys().map(String::as_str).collect();
    let expected_keys: std::collections::BTreeSet<&str> = [
        "schema",
        "host_id",
        "revision",
        "topology_generation",
        "observed_at_ms",
        "free_cpu_cores",
        "free_memory_mib",
        "total_memory_mib",
        "free_storage_mib",
        "cgroup_v2_delegated",
        "accelerators",
        "warm_model_digests",
        "kv_cache_prefixes",
        "peer_links",
        "views",
    ]
    .into_iter()
    .collect();
    assert_eq!(actual_keys, expected_keys);
    assert_eq!(offer["schema"], "molten.compute.offer.v1");
    assert!(offer["host_id"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(offer["revision"].as_u64().unwrap_or(0) >= 1);
    assert!(offer["topology_generation"].as_u64().unwrap_or(0) >= 1);
    assert!(offer["observed_at_ms"].as_u64().unwrap_or(0) > 0);
    assert!(offer["free_cpu_cores"].is_u64());
    assert!(offer["total_memory_mib"].as_u64().is_some_and(|m| m > 0));
    assert!(offer["free_memory_mib"].as_u64().unwrap_or(u64::MAX) <= offer["total_memory_mib"].as_u64().unwrap_or(0));
    assert!(offer["free_storage_mib"].is_u64());
    assert!(offer["cgroup_v2_delegated"].is_boolean());
    assert!(offer["accelerators"].is_array());
    assert!(offer["peer_links"].is_array());
    assert!(offer["views"].as_array().is_some_and(|views| !views.is_empty()));
    Ok(())
}

#[test]
fn compute_serve_max_ticks_increments_revision_monotonically() -> CliResult<()> {
    let dir = temp_dir("compute-serve-ticks")?;
    let offer_path = dir.join("compute-offer.v1.json");

    let output = molten_cmd()
        .args([
            "compute",
            "serve",
            "--max-ticks",
            "2",
            "--interval-secs",
            "1",
            "--offer-path",
        ])
        .arg(&offer_path)
        .output()?;
    assert_success(&output, "molten compute serve --max-ticks 2");

    let summary: serde_json::Value = serde_json::from_str(&stdout(&output))?;
    assert_eq!(summary["ticks_completed"], 2);
    assert_eq!(summary["revision"], 2);
    assert!(summary["topology_generation"].as_u64().unwrap_or(0) >= 1);

    let offer: serde_json::Value = serde_json::from_slice(&std::fs::read(&offer_path)?)?;
    assert_eq!(offer["revision"], 2);
    Ok(())
}

#[cfg(unix)]
#[test]
fn compute_serve_fails_closed_on_symlink_target_and_symlink_ancestor() -> CliResult<()> {
    let dir = temp_dir("compute-serve-symlink")?;

    // 1. Symlink target must fail closed without modifying victim.
    let victim = dir.join("victim.json");
    std::fs::write(&victim, b"PROTECTED_SENTINEL")?;
    let sym_offer = dir.join("compute-offer.v1.json");
    std::os::unix::fs::symlink(&victim, &sym_offer)?;

    let out_target = molten_cmd().args(["compute", "serve", "--once", "--offer-path"]).arg(&sym_offer).output()?;
    assert_failure(&out_target, "compute serve onto symlink target");
    assert_eq!(std::fs::read(&victim)?, b"PROTECTED_SENTINEL");

    // 2. Symlink ancestor directory must fail closed without creating file inside real target.
    let real_dir = dir.join("real");
    std::fs::create_dir_all(&real_dir)?;
    let link_dir = dir.join("link");
    std::os::unix::fs::symlink(&real_dir, &link_dir)?;
    let through_link = link_dir.join("compute-offer.v1.json");

    let out_ancestor = molten_cmd().args(["compute", "serve", "--once", "--offer-path"]).arg(&through_link).output()?;
    assert_failure(&out_ancestor, "compute serve through symlink ancestor");
    assert!(!real_dir.join("compute-offer.v1.json").exists());
    Ok(())
}

#[test]
fn compute_offers_preserves_default_json_and_supports_fleet_gres_format() -> CliResult<()> {
    let default_out = molten_cmd().args(["compute", "offers", "--json"]).output()?;
    assert_success(&default_out, "molten compute offers --json");
    let default_json: serde_json::Value = serde_json::from_str(&stdout(&default_out))?;
    assert_eq!(default_json["offer"]["schema"], "molten.compute.offer.v1");
    assert!(default_json["inventory"].is_object());

    let fleet_out = molten_cmd().args(["compute", "offers", "--format", "fleet-gres"]).output()?;
    assert_success(&fleet_out, "molten compute offers --format fleet-gres");
    let fleet_json: serde_json::Value = serde_json::from_str(&stdout(&fleet_out))?;
    assert_eq!(fleet_json["schema"], "molten.compute.offer.v1");
    assert!(fleet_json["accelerators"].is_array());
    assert!(fleet_json["peer_links"].is_array());
    Ok(())
}
