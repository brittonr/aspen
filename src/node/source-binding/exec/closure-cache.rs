//! Cohort-local cache of a successful declared-closure NAR measurement.
//!
//! Nix store paths are immutable and the key binds the exact output, trust key,
//! binding, selected executable, and every retained closure input of the
//! declared profile. The cache cannot stand in for signature, executable,
//! output-closure or retained-input checks; those still run on every
//! invocation. A missing or mismatched cache re-runs the NAR measurement.

use super::*;

const CACHE_DIR: &str = "cache";
const CACHE_PATH: &str = "cache/source-closure-validation.json";
const CACHE_SCHEMA: &str = "molten-source-closure-cache-v2";
const CACHE_MAX_BYTES: u64 = 4_096;

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    schema: String,
    key: String,
}

pub(super) struct KeyRefs<'a> {
    pub(super) binding_ref: &'a str,
    pub(super) executing_ref: &'a str,
}

/// Bind the cache entry to every input whose change requires a new measurement.
pub(super) fn key(
    output: &cap_std::fs::Dir,
    trust: &Trust,
    profile: &molten_core::startup_binding::closure::Profile,
    refs: KeyRefs<'_>,
) -> crate::failures::Result<String> {
    let mut retained = Vec::with_capacity(profile.roles.len().saturating_add(1));
    retained.push(crate::codec::string(crate::codec::content_ref_from_bytes(&read(
        output,
        profile.file,
        molten_core::startup_binding::closure::MAX_CLOSURE_BYTES,
    )?)));
    for role in profile.roles {
        retained.push(crate::codec::string(crate::codec::content_ref_from_bytes(&read(
            output,
            &format!("{role}-closure"),
            molten_core::startup_binding::closure::MAX_GRAPH_BYTES,
        )?)));
    }
    debug_assert_eq!(retained.len(), profile.roles.len().saturating_add(1));
    debug_assert!(!refs.binding_ref.is_empty());
    crate::codec::canonical_hash(&crate::codec::record("molten-source-closure-cache-key-v2", vec![
        crate::codec::string(trust.output.to_string_lossy().as_ref()),
        crate::codec::string(&trust.public_key),
        crate::codec::string(profile.schema),
        crate::codec::string(refs.binding_ref),
        crate::codec::string(refs.executing_ref),
        crate::codec::sequence(retained),
    ]))
}

fn read(output: &cap_std::fs::Dir, name: &str, maximum: u64) -> crate::failures::Result<Vec<u8>> {
    measure::read(output, name, maximum)
}

pub(super) fn is_valid(root: &crate::node_state::DirectoryRoot, key: &str) -> bool {
    let Ok(path) = crate::node_state::RelativePath::parse(CACHE_PATH) else {
        return false;
    };
    let Ok(bytes) = root.read(&path, CACHE_MAX_BYTES) else {
        return false;
    };
    serde_json::from_slice::<Entry>(&bytes).is_ok_and(|entry| entry.schema == CACHE_SCHEMA && entry.key == key)
}

/// Best-effort cache publication. Failure never changes source-admission success.
pub(super) fn record(root: &crate::node_state::DirectoryRoot, key: &str) {
    let Ok(directory) = crate::node_state::RelativePath::parse(CACHE_DIR) else {
        return;
    };
    let Ok(path) = crate::node_state::RelativePath::parse(CACHE_PATH) else {
        return;
    };
    if root.create_dir_all(&directory).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(&Entry {
        schema: CACHE_SCHEMA.to_string(),
        key: key.to_string(),
    }) else {
        return;
    };
    if let Ok(()) = root.write(&path, &bytes) {}
}
