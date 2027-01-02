//! Actual NAR measurement and completeness checks for one profile-declared measured closure.

/// Parses the profile's retained closure and checks it against the retained graph bytes.
pub(super) fn read(
    root: &cap_std::fs::Dir,
    profile: &molten_core::startup_binding::closure::Profile,
) -> crate::failures::Result<molten_core::startup_binding::closure::Closure> {
    let bytes = super::measure::read(root, profile.file, molten_core::startup_binding::closure::MAX_CLOSURE_BYTES)?;
    let measured: molten_core::startup_binding::closure::Closure =
        serde_json::from_slice(&bytes).map_err(|error| super::invalid(format!("measured closure: {error}")))?;
    let mut graphs = Vec::with_capacity(profile.roles.len());
    for role in profile.roles {
        graphs.push(read_graph(root, role)?);
    }
    molten_core::startup_binding::closure::validate(&measured, &graphs, profile)
        .map_err(|issue| super::invalid(format!("incomplete measured {}: {issue:?}", profile.file)))?;
    Ok(measured)
}

/// NAR-measures every listed path through the store and requires each recorded identity.
pub(super) fn measure(
    store: &dyn super::store::Store,
    measured: &molten_core::startup_binding::closure::Closure,
) -> crate::failures::Result<()> {
    for batch in measured.paths.chunks(super::process::HASH_BATCH) {
        let paths: Vec<std::path::PathBuf> = batch.iter().map(|entry| entry.path.clone().into()).collect();
        let digests = store.nar_refs(&paths)?;
        if digests.len() != batch.len() {
            return Err(super::invalid("NAR measurement batch returned the wrong number of digests"));
        }
        if let Some((entry, _)) = batch.iter().zip(&digests).find(|(entry, digest)| entry.nar_ref != **digest) {
            return Err(super::invalid(format!("source NAR identity mismatch: {}", entry.path)));
        }
    }
    Ok(())
}

fn read_graph(
    root: &cap_std::fs::Dir,
    role: &str,
) -> crate::failures::Result<molten_core::startup_binding::closure::Graph> {
    let bytes =
        super::measure::read(root, &format!("{role}-closure"), molten_core::startup_binding::closure::MAX_GRAPH_BYTES)?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| super::invalid(format!("source build graph is not UTF-8: {error}")))?;
    let mut paths = std::collections::BTreeSet::new();
    for path in text.lines().filter(|line| molten_core::store_path::has_canonical_store_prefix(line)) {
        if !molten_core::startup_binding::closure::is_store_root(path) {
            return Err(super::invalid("source build graph contains a non-root store path"));
        }
        paths.insert(path);
        if paths.len() > molten_core::startup_binding::closure::MAX_PATHS {
            return Err(super::invalid("source build graph path bound exceeded"));
        }
    }
    debug_assert!(paths.len() <= molten_core::startup_binding::closure::MAX_PATHS);
    debug_assert!(!role.is_empty());
    Ok(molten_core::startup_binding::closure::Graph {
        role: role.to_string(),
        graph_ref: crate::codec::content_ref_from_bytes(&bytes),
        paths: paths.into_iter().map(str::to_string).collect(),
    })
}
