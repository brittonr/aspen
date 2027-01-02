//! Canonical receipts, anchor reconstruction, and bounded symlink-safe I/O for `dev`.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

use std::io::Read as _;
use std::io::Write as _;

pub(crate) const DEV_SHUTDOWN_RECEIPT_SCHEMA: &str = "dev-ephemeral-shutdown-receipt-v1";
pub(crate) const DEV_DEPLOY_RECEIPT_SCHEMA: &str = "dev-ephemeral-deploy-receipt-v1";
pub(crate) const DEV_MANTLE_BUILD_RECEIPT_SCHEMA: &str = "dev-mantle-build-receipt-v1";
pub(crate) const DEV_STARTUP_RECEIPT_FILE: &str = "dev-ephemeral-startup-receipt.json";
pub(crate) const DEV_CA_KEY_REL: &str = "keyring/dev-ca.key";
pub(crate) const DEV_SESSION_TOKEN_REL: &str = "keyring/dev-session.token";
pub(crate) const DEV_SESSION_SCOPE: &str = "dev.cluster.deploy";
pub(crate) const MAX_DEV_RECEIPT_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_DEV_KEY_BYTES: u64 = 128;
pub(crate) const MAX_DEV_TOKEN_BYTES: u64 = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DevNodeStartupRecord {
    pub(crate) node_id: String,
    pub(crate) state_root: String,
    pub(crate) listener_addr: String,
    pub(crate) trust: String,
    pub(crate) status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DevClusterStartupReceipt {
    pub(crate) schema: String,
    pub(crate) trust: String,
    pub(crate) wire_domain: String,
    pub(crate) cluster_id: String,
    pub(crate) anchor_ref: String,
    pub(crate) state_root_ref: String,
    pub(crate) keyring_ref: String,
    pub(crate) ca_key_ref: String,
    pub(crate) listener_addr: String,
    pub(crate) session_subject_ref: String,
    pub(crate) startup_elapsed_ms: u64,
    pub(crate) nodes: Vec<DevNodeStartupRecord>,
    pub(crate) receipt_digest_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DevShutdownReceipt {
    pub(crate) schema: String,
    pub(crate) trust: String,
    pub(crate) cluster_id: String,
    pub(crate) anchor_ref: String,
    pub(crate) stopped_nodes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DevDeployReceipt {
    pub(crate) schema: String,
    pub(crate) trust: String,
    pub(crate) wire_domain: String,
    pub(crate) cluster_id: String,
    pub(crate) anchor_ref: String,
    pub(crate) actor_name: String,
    pub(crate) bundle_ref: String,
    pub(crate) component_digest_blake3: String,
    pub(crate) target_nodes: Vec<String>,
    pub(crate) deployment_dir: String,
    pub(crate) admission_nonce_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DevBuildReceipt {
    pub(crate) schema: String,
    pub(crate) bundle_schema: String,
    pub(crate) bundle_name: String,
    pub(crate) bundle_ref: String,
    pub(crate) manifest_blake3: String,
    pub(crate) cohort_blake3: String,
    pub(crate) final_portable_path: String,
    pub(crate) final_portable_digest_blake3: String,
    pub(crate) final_portable_bytes: u64,
    pub(crate) wit_input_count: usize,
    pub(crate) stage_receipt_count: usize,
    pub(crate) verified_local_members: usize,
    pub(crate) cross_build_invoked: bool,
}

pub(crate) fn domain_blake3_ref(domain: &str, payload: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&(domain.len() as u64).to_le_bytes());
    hasher.update(domain.as_bytes());
    hasher.update(&(payload.len() as u64).to_le_bytes());
    hasher.update(payload);
    format!("blake3:{}", hasher.finalize().to_hex())
}

pub(crate) fn compute_startup_receipt_digest(receipt: &DevClusterStartupReceipt) -> String {
    let mut material = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        receipt.schema,
        receipt.trust,
        receipt.wire_domain,
        receipt.cluster_id,
        receipt.anchor_ref,
        receipt.state_root_ref,
        receipt.keyring_ref,
        receipt.ca_key_ref,
        receipt.listener_addr,
        receipt.session_subject_ref,
    );
    for node in &receipt.nodes {
        material.push('|');
        material.push_str(&node.node_id);
        material.push('@');
        material.push_str(&node.listener_addr);
    }
    debug_assert!(!receipt.schema.is_empty());
    debug_assert!(!material.is_empty());
    domain_blake3_ref(molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA, material.as_bytes())
}

pub(crate) fn load_and_verify_startup_receipt(
    root: &std::path::Path,
) -> molten::failures::Result<DevClusterStartupReceipt> {
    reject_if_symlink(root)?;
    let receipt_path = root.join(DEV_STARTUP_RECEIPT_FILE);
    let raw = read_bounded_regular_text(&receipt_path, MAX_DEV_RECEIPT_BYTES)?;
    let receipt: DevClusterStartupReceipt = serde_json::from_str(&raw).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("invalid dev startup receipt JSON: {err}"))
    })?;
    if receipt.schema != molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "unexpected dev startup receipt schema `{}`; expected `{}`",
            receipt.schema,
            molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA
        )));
    }
    if receipt.trust != molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL
        || receipt.wire_domain != molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN
    {
        return Err(molten::failures::Failure::invalid_harness(
            "dev startup receipt trust domain mismatch; refusing non-dev root",
        ));
    }
    let expected_digest = compute_startup_receipt_digest(&receipt);
    if receipt.receipt_digest_blake3 != expected_digest {
        return Err(molten::failures::Failure::invalid_harness("dev startup receipt digest verification failed"));
    }
    debug_assert_eq!(receipt.receipt_digest_blake3, expected_digest);
    debug_assert_eq!(receipt.trust, molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL);
    Ok(receipt)
}

/// Reconstruct and verify the cluster's [`DevTrustAnchor`] from its isolated keyring and startup
/// receipt fail-closed.
pub(crate) fn reconstruct_dev_anchor(
    root: &std::path::Path,
    receipt: &DevClusterStartupReceipt,
) -> molten::failures::Result<molten::delegation::isolation::DevTrustAnchor> {
    let key_path = root.join(DEV_CA_KEY_REL);
    let key_bytes = read_bounded_regular_bytes(&key_path, MAX_DEV_KEY_BYTES)?;
    if key_bytes.len() != 32 {
        return Err(molten::failures::Failure::invalid_harness("dev CA key must be exactly 32 bytes"));
    }
    let ca_key_ref = domain_blake3_ref("aspen.dev.ca-key.v1", &key_bytes);
    if ca_key_ref != receipt.ca_key_ref {
        return Err(molten::failures::Failure::invalid_harness(
            "dev CA key digest does not match startup receipt ca_key_ref",
        ));
    }
    let anchor = molten::delegation::isolation::DevEphemeralCa::verify_and_mint(
        &molten::delegation::isolation::DevEphemeralAnchorInput {
            cluster_id: &receipt.cluster_id,
            state_root_ref: &receipt.state_root_ref,
            keyring_ref: &receipt.keyring_ref,
            listener_addr: &receipt.listener_addr,
            ca_key_ref: &ca_key_ref,
        },
    )
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev trust anchor rejected: {err}")))?;
    if anchor.anchor_ref() != receipt.anchor_ref {
        return Err(molten::failures::Failure::invalid_harness(
            "reconstructed DevTrustAnchor ref differs from startup receipt anchor_ref",
        ));
    }
    debug_assert_eq!(anchor.anchor_ref(), receipt.anchor_ref);
    debug_assert_eq!(key_bytes.len(), 32);
    Ok(anchor)
}

pub(crate) fn reject_if_symlink(path: &std::path::Path) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(molten::failures::Failure::invalid_harness(format!("refusing symlink path {}", path.display())))
        }
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(molten::failures::Failure::from(err)),
    }
}

pub(crate) fn read_bounded_regular_bytes(path: &std::path::Path, max_bytes: u64) -> molten::failures::Result<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).map_err(molten::failures::Failure::from)?;
    if meta.file_type().is_symlink() {
        return Err(molten::failures::Failure::invalid_harness(format!("refusing symlink path {}", path.display())));
    }
    if !meta.file_type().is_file() {
        return Err(molten::failures::Failure::invalid_harness(format!("expected regular file at {}", path.display())));
    }
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if (bytes.len() as u64) > max_bytes {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "{} exceeds {max_bytes}-byte bound",
            path.display()
        )));
    }
    debug_assert!((bytes.len() as u64) <= max_bytes);
    debug_assert!(meta.file_type().is_file());
    Ok(bytes)
}

pub(crate) fn read_bounded_regular_text(path: &std::path::Path, max_bytes: u64) -> molten::failures::Result<String> {
    let bytes = read_bounded_regular_bytes(path, max_bytes)?;
    String::from_utf8(bytes).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("{} is not valid UTF-8: {err}", path.display()))
    })
}

pub(crate) fn create_restricted_dir(path: &std::path::Path) -> molten::failures::Result<()> {
    reject_if_symlink(path)?;
    std::fs::create_dir_all(path).map_err(molten::failures::Failure::from)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(molten::failures::Failure::from)?;
    }
    Ok(())
}

pub(crate) fn write_atomic_restricted(path: &std::path::Path, contents: &[u8]) -> molten::failures::Result<()> {
    reject_if_symlink(path)?;
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("atomic write target requires a parent directory"))?;
    let leaf = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("atomic write target requires valid UTF-8 leaf"))?;
    std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    let nonce = molten::daemon_core::random_staging_nonce()?;
    let temp_path = parent.join(format!(".{leaf}.tmp.{}", hex::encode(nonce)));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let write_res = (|| -> molten::failures::Result<()> {
        let mut file = options.open(&temp_path).map_err(molten::failures::Failure::from)?;
        file.write_all(contents).map_err(molten::failures::Failure::from)?;
        file.sync_all().map_err(molten::failures::Failure::from)?;
        drop(file);
        std::fs::rename(&temp_path, path).map_err(molten::failures::Failure::from)
    })();
    if let Err(err) = write_res {
        if let Err(cleanup_err) = std::fs::remove_file(&temp_path)
            && cleanup_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "{err}; additionally failed to clean up temporary file {}: {cleanup_err}",
                temp_path.display()
            )));
        }
        return Err(err);
    }
    debug_assert!(path.exists());
    debug_assert!(!temp_path.exists());
    Ok(())
}

pub(crate) fn current_unix_epoch_secs() -> molten::failures::Result<u64> {
    let mut clock = molten::world_witness::live_clock()?;
    molten::world_witness::WallClock::unix_seconds(&mut clock)
}
