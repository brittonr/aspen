use super::*;

#[path = "observe/fs.rs"]
mod fs;
#[cfg(test)]
#[path = "observe/tests.rs"]
mod tests;

pub(super) fn read_observed_member(root: &cap_std::fs::Dir, path: &str) -> Outcome<Vec<u8>> {
    fs::read_observed_member(root, path)
}

pub(super) fn hash_observed_member(
    root: &cap_std::fs::Dir,
    path: &std::path::Path,
    maximum: u64,
    block: &mut [u8],
) -> Outcome<(blake3::Hash, cap_std::fs::Metadata)> {
    fs::hash_observed_member(root, path, maximum, block)
}

const STATE_TREE_MAX_ENTRIES: usize = 4_096;
pub(super) const STATE_TREE_MAX_BYTES: u64 = 256 * 1_024 * 1_024;
pub(super) const STATE_HASH_BLOCK_BYTES: usize = 16 * 1_024;

struct ObservationSource {
    binding_ref: String,
    config_ref: String,
    startup_ref: String,
    executable_ref: String,
}

struct OpenedObservePaths {
    root_text: String,
    package_text: String,
    output_parent: std::path::PathBuf,
    root: cap_std::fs::Dir,
    package: cap_std::fs::Dir,
}

fn open_observe_paths(input: &super::super::def::StateObserveInput) -> Outcome<OpenedObservePaths> {
    if !matches!(input.phase.as_str(), "pre" | "post") || input.target != "health-receipt.preserves" {
        return Err(molten::failures::Failure::invalid_harness("unsupported VM state observation phase or target"));
    }
    let root_path = std::fs::canonicalize(&input.state_root).map_err(molten::failures::Failure::from)?;
    let package_path = std::fs::canonicalize(&input.package_path).map_err(molten::failures::Failure::from)?;
    let parent = input
        .out
        .parent()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("observation output needs a parent"))?;
    let output_parent = std::fs::canonicalize(parent).map_err(molten::failures::Failure::from)?;
    if !input.out.is_absolute() || output_parent.starts_with(&root_path) {
        return Err(molten::failures::Failure::invalid_harness("observation output must be outside protected root"));
    }
    let root_text = root_path
        .to_str()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("state root is not UTF-8"))?
        .to_owned();
    let package_text = package_path
        .to_str()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("package path is not UTF-8"))?
        .to_owned();
    let root = cap_std::fs::Dir::open_ambient_dir(&root_path, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    let package = cap_std::fs::Dir::open_ambient_dir(&package_path, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    debug_assert!(!output_parent.starts_with(&root_path));
    debug_assert!(input.out.is_absolute());
    Ok(OpenedObservePaths {
        root_text,
        package_text,
        output_parent,
        root,
        package,
    })
}

fn run_legacy_audit_only(root: &cap_std::fs::Dir) -> Outcome<()> {
    let raw = read_observed_member(root, molten::daemon_core::SOURCE_GATE_TRUST_FILE)?;
    let diag = molten::delegation::noble_admit::audit_legacy_source_gate_trust_json_only(&raw);
    eprintln!(
        "nixos-vm state-observe legacy-audit is_admitted={} is_utf8_json_object={} byte_len={} raw_bytes_blake3={}",
        diag.is_admitted,
        diag.is_utf8_json_object,
        diag.byte_len,
        diag.raw_bytes_blake3.as_hex()
    );
    Err(molten::failures::Failure::invalid_harness(
        "nixos-vm state-observe --legacy-audit is strictly read-only and never admits state observation",
    ))
}

pub(super) fn run_state_observe(input: super::super::def::StateObserveInput) -> Outcome<()> {
    use cap_std::fs::MetadataExt;
    let paths = open_observe_paths(&input)?;
    let root_meta = paths.root.dir_metadata().map_err(molten::failures::Failure::from)?;
    if input.legacy_audit {
        return run_legacy_audit_only(&paths.root);
    }
    let mut block = [0u8; STATE_HASH_BLOCK_BYTES];
    let source = observation_source(&paths.root, &paths.package, &input.target_node, None, &mut block)?;
    let is_target_absent = match paths.root.symlink_metadata(&input.target) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Ok(_) => false,
        Err(error) => return Err(molten::failures::Failure::from(error)),
    };
    let tree_ref = observe_vm_state_tree(&paths.root, &mut block)?;
    let value = molten::machine::vm_state_observation_value(&molten::machine::VmStateObservationInput {
        phase: &input.phase,
        target_node: &input.target_node,
        state_root: &paths.root_text,
        target: &input.target,
        tree_ref: &tree_ref,
        root_uid: root_meta.uid(),
        root_gid: root_meta.gid(),
        root_mode: root_meta.mode() & 0o7777,
        target_absent: is_target_absent,
        package_path: &paths.package_text,
        executable_ref: &source.executable_ref,
        startup_ref: &source.startup_ref,
        config_ref: &source.config_ref,
        binding_ref: &source.binding_ref,
    })?;
    let name = input
        .out
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("observation output needs a UTF-8 leaf"))?;
    let output = molten::node_state::DirectoryRoot::open_existing(&paths.output_parent)?;
    debug_assert!(!tree_ref.is_empty());
    debug_assert!(!name.is_empty());
    output.write_new(&molten::node_state::RelativePath::parse(name)?, molten::codec::to_text(&value)?.as_bytes())
}

pub(super) fn observe_vm_state_tree(root: &cap_std::fs::Dir, block: &mut [u8]) -> Outcome<String> {
    use cap_std::fs::MetadataExt;
    let mut hasher = blake3::Hasher::new_derive_key("molten.nixos-vm.protected-state-tree.v1");
    let mut entries = vec![std::path::PathBuf::new()];
    let mut total_bytes = 0u64;
    let mut entry_count = 0usize;
    while let Some(relative) = entries.pop() {
        entry_count = entry_count.saturating_add(1);
        let path = if relative.as_os_str().is_empty() {
            std::path::Path::new(".")
        } else {
            &relative
        };
        let meta = root.symlink_metadata(path).map_err(molten::failures::Failure::from)?;
        let name =
            relative.to_str().ok_or_else(|| molten::failures::Failure::invalid_harness("non-UTF8 state path"))?;
        let length_bytes = u64::try_from(name.len())
            .map_err(|_| molten::failures::Failure::invalid_harness("state path length overflow"))?;
        hasher.update(&length_bytes.to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update(&meta.mode().to_le_bytes());
        hasher.update(&meta.uid().to_le_bytes());
        hasher.update(&meta.gid().to_le_bytes());
        if meta.is_dir() {
            hasher.update(b"d");
            let remaining = STATE_TREE_MAX_ENTRIES.saturating_sub(entry_count).saturating_sub(entries.len());
            let mut children = Vec::new();
            for entry in root.read_dir(path).map_err(molten::failures::Failure::from)? {
                if children.len() >= remaining {
                    return Err(molten::failures::Failure::invalid_harness("VM state tree entry bound exceeded"));
                }
                children.push(relative.join(entry.map_err(molten::failures::Failure::from)?.file_name()));
            }
            let after = root.symlink_metadata(path).map_err(molten::failures::Failure::from)?;
            if !fs::has_same_observed_metadata(&meta, &after) {
                return Err(molten::failures::Failure::invalid_harness("state directory changed during observation"));
            }
            children.sort_unstable();
            entries.extend(children.into_iter().rev());
        } else if meta.is_file() {
            let (digest, observed) =
                hash_observed_member(root, path, u64::saturating_sub(STATE_TREE_MAX_BYTES, total_bytes), block)?;
            if !fs::has_same_observed_metadata(&meta, &observed) {
                return Err(molten::failures::Failure::invalid_harness("state file changed before observation"));
            }
            total_bytes = total_bytes.saturating_add(observed.len());
            hasher.update(b"f");
            hasher.update(b"blake3:");
            hasher.update(digest.to_hex().as_bytes());
        } else {
            return Err(molten::failures::Failure::invalid_harness("unsupported protected state entry"));
        }
    }
    debug_assert!(entry_count >= 1 && entry_count <= STATE_TREE_MAX_ENTRIES);
    debug_assert!(total_bytes <= STATE_TREE_MAX_BYTES);
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

/// Strictly verifies the observed `source-gate-trust.v2.preserves` canonical Preserves v2
/// `vein_envelope` against externally pinned [`PinnedTrustRootSet`] and binds `target_node` and
/// `expected_bin_blake3` in constant time.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
pub(crate) struct ExpectedTrustTarget<'a> {
    pub(crate) target_node: &'a str,
    pub(crate) expected_bin_blake3: &'a str,
}

pub(crate) fn verify_observed_source_gate_trust_v2(
    root: &cap_std::fs::Dir,
    expected: ExpectedTrustTarget<'_>,
    pinned_roots: &molten::delegation::noble_admit::PinnedTrustRootSet,
) -> Outcome<molten::delegation::noble_admit::AdmittedSourceGateTrust> {
    let ExpectedTrustTarget {
        target_node,
        expected_bin_blake3,
    } = expected;
    let expected_bin = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(expected_bin_blake3)
        .map_err(|error| {
            molten::failures::Failure::invalid_harness(format!("invalid observed binary hash: {error}"))
        })?;
    let envelope_bytes = read_observed_member(root, molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE)?;
    let admitted =
        molten::delegation::noble_admit::verify_source_gate_trust_ed25519_with_set(&envelope_bytes, pinned_roots)
            .map_err(|error| {
                molten::failures::Failure::invalid_harness(format!("observed source-gate-trust v2 denied: {error}"))
            })?;
    if admitted.claims.host != target_node {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "observed source-gate-trust v2 host `{}` does not match target_node `{target_node}`",
            admitted.claims.host
        )));
    }
    if !admitted.claims.molten_bin_blake3.ct_eq(&expected_bin) {
        return Err(molten::failures::Failure::invalid_harness(
            "observed source-gate-trust v2 molten_bin_blake3 does not match package executable",
        ));
    }
    debug_assert_eq!(admitted.claims.host, target_node);
    debug_assert!(admitted.claims.molten_bin_blake3.ct_eq(&expected_bin));
    Ok(admitted)
}

fn observation_source(
    root: &cap_std::fs::Dir,
    package: &cap_std::fs::Dir,
    target_node: &str,
    pinned_roots: Option<&molten::delegation::noble_admit::PinnedTrustRootSet>,
    block: &mut [u8],
) -> Outcome<ObservationSource> {
    let Some(pinned_roots) = pinned_roots else {
        return Err(molten::failures::Failure::invalid_harness(
            "observed source-gate-trust requires externally pinned PinnedTrustRootSet; pass --legacy-audit for \
             read-only non-admitting JSON inspection",
        ));
    };
    let (digest, _) = hash_observed_member(
        package,
        std::path::Path::new("bin/molten"),
        molten::node_state::MAX_EXECUTABLE_BYTES,
        block,
    )?;
    let bin_hex = digest.to_hex().to_string();
    let _admitted = verify_observed_source_gate_trust_v2(
        root,
        ExpectedTrustTarget {
            target_node,
            expected_bin_blake3: &bin_hex,
        },
        pinned_roots,
    )?;
    let binding = read_observed_member(package, "binding.json")?;
    let binding_ref = molten::codec::content_ref_from_bytes(&binding);
    let config = fs::read_observed_preserves(root, "config.preserves")?;
    let config_ref = molten::codec::canonical_hash(&config)?;
    let startup =
        molten::kernel::parse_node_startup_receipt(&fs::read_observed_preserves(root, "startup-receipt.preserves")?)?;
    if startup.config_ref != config_ref || startup.version_refs.as_slice() != [binding_ref.as_str()] {
        return Err(molten::failures::Failure::invalid_harness(
            "observed startup is not bound to selected package/config",
        ));
    }
    let executable_ref = format!("blake3:{bin_hex}");
    let binding_json: serde_json::Value = serde_json::from_slice(&binding)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("observed binding: {error}")))?;
    if binding_json.get("executable_ref").and_then(serde_json::Value::as_str) != Some(executable_ref.as_str()) {
        return Err(molten::failures::Failure::invalid_harness("observed executable differs from source binding"));
    }
    debug_assert_eq!(startup.config_ref, config_ref);
    debug_assert!(executable_ref.starts_with("blake3:"));
    Ok(ObservationSource {
        binding_ref,
        config_ref,
        startup_ref: startup.receipt_ref,
        executable_ref,
    })
}
