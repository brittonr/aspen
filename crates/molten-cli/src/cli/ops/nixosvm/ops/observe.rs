use super::*;

const STATE_TREE_MAX_ENTRIES: usize = 4_096;
pub(super) const STATE_TREE_MAX_BYTES: u64 = 256 * 1_024 * 1_024;
pub(super) const STATE_HASH_BLOCK_BYTES: usize = 16 * 1_024;

struct ObservationSource {
    binding_ref: String,
    config_ref: String,
    startup_ref: String,
    executable_ref: String,
}

pub(super) fn run_state_observe(input: super::super::command::StateObserveInput) -> Outcome<()> {
    use cap_std::fs::MetadataExt;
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
        .ok_or_else(|| molten::failures::Failure::invalid_harness("state root is not UTF-8"))?;
    let package_text = package_path
        .to_str()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("package path is not UTF-8"))?;
    let root = cap_std::fs::Dir::open_ambient_dir(&root_path, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    let package = cap_std::fs::Dir::open_ambient_dir(&package_path, cap_std::ambient_authority())
        .map_err(molten::failures::Failure::from)?;
    let root_meta = root.dir_metadata().map_err(molten::failures::Failure::from)?;
    if input.legacy_audit {
        let raw = read_observed_member(&root, molten::daemon_core::SOURCE_GATE_TRUST_FILE)?;
        let diag = molten::delegation::noble_admit::audit_legacy_source_gate_trust_json_only(&raw);
        eprintln!(
            "nixos-vm state-observe legacy-audit is_admitted={} is_utf8_json_object={} byte_len={} raw_bytes_blake3={}",
            diag.is_admitted,
            diag.is_utf8_json_object,
            diag.byte_len,
            diag.raw_bytes_blake3.as_hex()
        );
        return Err(molten::failures::Failure::invalid_harness(
            "nixos-vm state-observe --legacy-audit is strictly read-only and never admits state observation",
        ));
    }
    let mut block = [0u8; STATE_HASH_BLOCK_BYTES];
    let source = observation_source(&root, &package, &input.target_node, None, &mut block)?;
    let is_target_absent = match root.symlink_metadata(&input.target) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Ok(_) => false,
        Err(error) => return Err(molten::failures::Failure::from(error)),
    };
    let tree_ref = observe_vm_state_tree(&root, &mut block)?;
    let value = molten::machine::vm_state_observation_value(&molten::machine::VmStateObservationInput {
        phase: &input.phase,
        target_node: &input.target_node,
        state_root: root_text,
        target: &input.target,
        tree_ref: &tree_ref,
        root_uid: root_meta.uid(),
        root_gid: root_meta.gid(),
        root_mode: root_meta.mode() & 0o7777,
        target_absent: is_target_absent,
        package_path: package_text,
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
    let output = molten::node_state::DirectoryRoot::open_existing(&output_parent)?;
    output.write_new(&molten::node_state::RelativePath::parse(name)?, molten::codec::to_text(&value)?.as_bytes())
}

pub(super) fn observe_vm_state_tree(root: &cap_std::fs::Dir, block: &mut [u8]) -> Outcome<String> {
    use cap_std::fs::MetadataExt;
    let mut hasher = blake3::Hasher::new_derive_key("molten.nixos-vm.protected-state-tree.v1");
    let mut entries = vec![std::path::PathBuf::new()];
    let mut total_bytes = 0u64;
    let mut entry_count = 0usize;
    while let Some(relative) = entries.pop() {
        entry_count += 1;
        let path = if relative.as_os_str().is_empty() {
            std::path::Path::new(".")
        } else {
            &relative
        };
        let meta = root.symlink_metadata(path).map_err(molten::failures::Failure::from)?;
        let name =
            relative.to_str().ok_or_else(|| molten::failures::Failure::invalid_harness("non-UTF8 state path"))?;
        let length = u64::try_from(name.len())
            .map_err(|_| molten::failures::Failure::invalid_harness("state path length overflow"))?;
        hasher.update(&length.to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update(&meta.mode().to_le_bytes());
        hasher.update(&meta.uid().to_le_bytes());
        hasher.update(&meta.gid().to_le_bytes());
        if meta.is_dir() {
            hasher.update(b"d");
            let remaining = STATE_TREE_MAX_ENTRIES - entry_count - entries.len();
            let mut children = Vec::new();
            for entry in root.read_dir(path).map_err(molten::failures::Failure::from)? {
                if children.len() >= remaining {
                    return Err(molten::failures::Failure::invalid_harness("VM state tree entry bound exceeded"));
                }
                children.push(relative.join(entry.map_err(molten::failures::Failure::from)?.file_name()));
            }
            let after = root.symlink_metadata(path).map_err(molten::failures::Failure::from)?;
            if !has_same_observed_metadata(&meta, &after) {
                return Err(molten::failures::Failure::invalid_harness("state directory changed during observation"));
            }
            children.sort_unstable();
            entries.extend(children.into_iter().rev());
        } else if meta.is_file() {
            let (digest, observed) = hash_observed_member(root, path, STATE_TREE_MAX_BYTES - total_bytes, block)?;
            if !has_same_observed_metadata(&meta, &observed) {
                return Err(molten::failures::Failure::invalid_harness("state file changed before observation"));
            }
            total_bytes += observed.len();
            hasher.update(b"f");
            hasher.update(b"blake3:");
            hasher.update(digest.to_hex().as_bytes());
        } else {
            return Err(molten::failures::Failure::invalid_harness("unsupported protected state entry"));
        }
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

/// Strictly verifies the observed `source-gate-trust.v2.preserves` canonical Preserves v2
/// `vein_envelope` against externally pinned [`PinnedTrustRootSet`] and binds `target_node` and
/// `expected_bin_blake3` in constant time.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
pub(crate) fn verify_observed_source_gate_trust_v2(
    root: &cap_std::fs::Dir,
    target_node: &str,
    expected_bin_blake3: &str,
    pinned_roots: &molten::delegation::noble_admit::PinnedTrustRootSet,
) -> Outcome<molten::delegation::noble_admit::AdmittedSourceGateTrust> {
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
    let _admitted = verify_observed_source_gate_trust_v2(root, target_node, &bin_hex, pinned_roots)?;
    let binding = read_observed_member(package, "binding.json")?;
    let binding_ref = molten::codec::content_ref_from_bytes(&binding);
    let config = read_observed_preserves(root, "config.preserves")?;
    let config_ref = molten::codec::canonical_hash(&config)?;
    let startup =
        molten::kernel::parse_node_startup_receipt(&read_observed_preserves(root, "startup-receipt.preserves")?)?;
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
    Ok(ObservationSource {
        binding_ref,
        config_ref,
        startup_ref: startup.receipt_ref,
        executable_ref,
    })
}

fn open_observed_member(root: &cap_std::fs::Dir, path: &std::path::Path) -> Outcome<cap_std::fs::File> {
    use cap_fs_ext::OpenOptionsFollowExt;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    let file = root.open_with(path, &options).map_err(molten::failures::Failure::from)?;
    if !file.metadata().map_err(molten::failures::Failure::from)?.is_file() {
        return Err(molten::failures::Failure::invalid_harness("observed member is not a regular file"));
    }
    Ok(file)
}

pub(super) fn read_observed_member(root: &cap_std::fs::Dir, path: &str) -> Outcome<Vec<u8>> {
    use std::io::Read;
    let mut file = open_observed_member(root, std::path::Path::new(path))?;
    let before = file.metadata().map_err(molten::failures::Failure::from)?;
    if before.len() > molten::node_state::MAX_NODE_STATE_FILE_BYTES {
        return Err(molten::failures::Failure::invalid_harness("observed member byte bound exceeded"));
    }
    let capacity = usize::try_from(before.len() + 1)
        .map_err(|_| molten::failures::Failure::invalid_harness("observed member size overflow"))?;
    let mut bytes = Vec::with_capacity(capacity);
    (&mut file)
        .take(before.len() + 1)
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    let after = file.metadata().map_err(molten::failures::Failure::from)?;
    if u64::try_from(bytes.len()).ok() != Some(before.len()) || !has_same_observed_metadata(&before, &after) {
        return Err(molten::failures::Failure::invalid_harness("member changed during observation"));
    }
    Ok(bytes)
}

fn read_observed_preserves(root: &cap_std::fs::Dir, path: &str) -> Outcome<preserves::IOValue> {
    let text = String::from_utf8(read_observed_member(root, path)?)
        .map_err(|_| molten::failures::Failure::invalid_harness("observed Preserves is not UTF-8"))?;
    molten::codec::parse_text(&text)
}

pub(super) fn hash_observed_member(
    root: &cap_std::fs::Dir,
    path: &std::path::Path,
    maximum: u64,
    block: &mut [u8],
) -> Outcome<(blake3::Hash, cap_std::fs::Metadata)> {
    use std::io::Read;
    let mut file = open_observed_member(root, path)?;
    let before = file.metadata().map_err(molten::failures::Failure::from)?;
    if before.len() > maximum {
        return Err(molten::failures::Failure::invalid_harness("observed file byte bound exceeded"));
    }
    let mut hasher = blake3::Hasher::new();
    let mut reader = (&mut file).take(before.len() + 1);
    let mut total = 0u64;
    loop {
        let read = reader.read(block).map_err(molten::failures::Failure::from)?;
        if read == 0 {
            break;
        }
        total += u64::try_from(read).map_err(|_| molten::failures::Failure::invalid_harness("read size overflow"))?;
        if total > before.len() {
            return Err(molten::failures::Failure::invalid_harness("observed file grew during observation"));
        }
        hasher.update(&block[..read]);
    }
    let after = file.metadata().map_err(molten::failures::Failure::from)?;
    let named = root.symlink_metadata(path).map_err(molten::failures::Failure::from)?;
    if total != before.len()
        || !has_same_observed_metadata(&before, &after)
        || !has_same_observed_metadata(&after, &named)
    {
        return Err(molten::failures::Failure::invalid_harness("observed file changed during readback"));
    }
    Ok((hasher.finalize(), after))
}

fn has_same_observed_metadata(left: &cap_std::fs::Metadata, right: &cap_std::fs::Metadata) -> bool {
    use cap_std::fs::MetadataExt;
    left.dev() == right.dev()
        && left.ino() == right.ino()
        && left.mode() == right.mode()
        && left.uid() == right.uid()
        && left.gid() == right.gid()
        && left.len() == right.len()
        && left.mtime() == right.mtime()
        && left.mtime_nsec() == right.mtime_nsec()
        && left.ctime() == right.ctime()
        && left.ctime_nsec() == right.ctime_nsec()
}

#[cfg(test)]
mod tests {

    use super::*;

    fn observe_test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
    }

    fn observe_pinned_test_root_set() -> molten::delegation::noble_admit::PinnedTrustRootSet {
        static OBSERVE_PINNED_PK: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
        let pk = OBSERVE_PINNED_PK.get_or_init(|| observe_test_signing_key(0x61).verifying_key().to_bytes());
        let pinned_root =
            molten::delegation::noble_admit::PinnedTrustRoot::from_compiled_anchor("observe-test-root", pk)
                .expect("compiled anchor");
        molten::delegation::noble_admit::PinnedTrustRootSet::from_pinned_roots(vec![pinned_root]).expect("set")
    }

    #[test]
    fn observed_source_gate_trust_v2_admits_pinned_root_and_denies_self_signed_and_legacy_audit() {
        let operator_key = observe_test_signing_key(0x61);
        let attacker_key = observe_test_signing_key(0xbb);
        let pinned_set = observe_pinned_test_root_set();

        let workspace = crate::test_support::process_workspace("nixosvm-observe-v2").expect("workspace");
        let state_root = workspace.join("state");
        let package_dir = workspace.join("pkg");
        std::fs::create_dir_all(&state_root).expect("mkdir state");
        std::fs::create_dir_all(&package_dir).expect("mkdir pkg");

        let bin_digest = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"observed-molten-bin");
        let valid_env = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
            molten::delegation::noble_admit::SourceGateTrustSignInput {
                host: "vm-node-1",
                molten_bin_path: "/run/current-system/sw/bin/molten",
                molten_bin_blake3: bin_digest.clone(),
                fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
                fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
            },
            &operator_key,
        )
        .expect("seal valid");
        std::fs::write(
            state_root.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
            valid_env.canonical_bytes(),
        )
        .expect("write v2");

        let dir = cap_std::fs::Dir::open_ambient_dir(&state_root, cap_std::ambient_authority()).expect("open dir");
        let admitted = verify_observed_source_gate_trust_v2(&dir, "vm-node-1", bin_digest.as_hex(), &pinned_set)
            .expect("admit valid observed v2");
        assert_eq!(admitted.claims.host, "vm-node-1");
        assert!(admitted.non_claims.is_asymmetric_signature_verified);
        assert!(!admitted.non_claims.is_legacy_json_fallback_used);

        // Wrong host denies fail-closed.
        assert!(verify_observed_source_gate_trust_v2(&dir, "vm-node-2", bin_digest.as_hex(), &pinned_set).is_err());

        // Wrong binary hash denies fail-closed.
        let wrong_bin = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"other-bin");
        assert!(verify_observed_source_gate_trust_v2(&dir, "vm-node-1", wrong_bin.as_hex(), &pinned_set).is_err());

        // Self-signed attacker envelope denies fail-closed.
        let attacker_env = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
            molten::delegation::noble_admit::SourceGateTrustSignInput {
                host: "vm-node-1",
                molten_bin_path: "/run/current-system/sw/bin/molten",
                molten_bin_blake3: bin_digest.clone(),
                fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
                fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
            },
            &attacker_key,
        )
        .expect("seal attacker");
        std::fs::write(
            state_root.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
            attacker_env.canonical_bytes(),
        )
        .expect("write attacker v2");
        assert!(verify_observed_source_gate_trust_v2(&dir, "vm-node-1", bin_digest.as_hex(), &pinned_set).is_err());

        // Legacy JSON under --legacy-audit never admits and writes NO observation file.
        std::fs::write(
            state_root.join(molten::daemon_core::SOURCE_GATE_TRUST_FILE),
            br#"{"output":"/nix/store/fake"}"#,
        )
        .expect("write legacy json");
        let obs_out = workspace.join("observation.preserves");
        let err = run_state_observe(super::super::super::command::StateObserveInput {
            phase: String::from("pre"),
            target_node: String::from("vm-node-1"),
            state_root: state_root.clone(),
            package_path: package_dir,
            target: String::from("health-receipt.preserves"),
            out: obs_out.clone(),
            legacy_audit: true,
        })
        .expect_err("--legacy-audit must never admit");
        assert!(err.to_string().contains("read-only"));
        assert!(!obs_out.exists(), "denied legacy-audit must not write an observation receipt");
    }
}
