//! Candidate bundle paths and value files inside an artifact store root.

pub(super) const PROFILE_FILE: &str = "bundle-profile.preserves";
pub(super) const REDACTED_DIR: &str = "redacted";

/// A bundle-relative path admitted by the materialization path rules.
pub(super) fn bundle_path(path: &str) -> crate::error::Result<crate::local_store::Locator> {
    // r[impl molten.filesystem_materialization.archive_members]
    crate::materialization::Path::parse_within(path, crate::materialization::DEFAULT_MAX_MATERIALIZATION_PATH_BYTES)?;
    crate::local_store::Locator::parse(path)
}

/// `artifacts/<directory>/<ref>.preserves`.
pub(super) fn artifact_path(directory: &str, reference: &str) -> crate::error::Result<crate::local_store::Locator> {
    molten_retention_core::guard::require_ref(reference, "retention file ref")?;
    let name = reference.replace(':', "_");
    molten_preserves_core::bounded::ensure_count_at_most(name.len(), MAX_REF_FILE_NAME, "retention ref file name")?;
    bundle_path(&format!("artifacts/{directory}/{name}.preserves"))
}

const MAX_REF_FILE_NAME: u64 = 128;

/// Materializes `value` as Preserves text at `path`.
pub(super) fn write_value(
    root: &crate::local_store::ArtifactStoreRoot,
    path: &crate::local_store::Locator,
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<()> {
    write_text(root, path, crate::preserves_rail::to_text(&crate::preserves_rail::iovalue_from_packed(value)?)?)
}

/// Materializes a text member at `path` under the bundle materialization policy.
pub(super) fn write_text(
    root: &crate::local_store::ArtifactStoreRoot,
    path: &crate::local_store::Locator,
    text: String,
) -> crate::error::Result<()> {
    // r[impl molten.filesystem_materialization.root]
    let payload = [crate::materialization::Payload::new(
        materialization_path(path)?,
        text.into_bytes(),
    )];
    let policy = super::seal::policy()?;
    let plan = crate::materialization::plan_payloads(&policy, &payload)?;
    let materialization_root = crate::materialization::Root::from_dir(root.root().try_clone_dir()?);
    materialization_root.materialize(&plan, &payload)?;
    Ok(())
}

fn materialization_path(path: &crate::local_store::Locator) -> crate::error::Result<String> {
    let components = path
        .as_path()
        .components()
        .map(|component| {
            let std::path::Component::Normal(component) = component else {
                return Err(crate::error::Failure::invalid_harness("retention bundle path is not normalized"));
            };
            component
                .to_str()
                .ok_or_else(|| crate::error::Failure::invalid_harness("retention bundle path must be UTF-8"))
        })
        .collect::<crate::error::Result<Vec<_>>>()?;
    Ok(components.join("/"))
}

/// The value stored as Preserves text at `path`.
pub(super) fn read_value(
    root: &crate::local_store::ArtifactStoreRoot,
    path: &crate::local_store::Locator,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    crate::preserves_rail::packed_from_iovalue(&read_io(root, path)?)
}

pub(super) fn read_io(
    root: &crate::local_store::ArtifactStoreRoot,
    path: &crate::local_store::Locator,
) -> crate::error::Result<preserves::IOValue> {
    crate::preserves_rail::parse_text(&root.root().read_to_string(path)?)
}

/// The `.preserves` files of `artifacts/<directory>` with their names, in listing order; none when
/// the directory does not exist.
pub(super) fn artifact_files(
    root: &crate::local_store::ArtifactStoreRoot,
    directory: &str,
) -> crate::error::Result<Vec<(String, crate::local_store::Locator)>> {
    let group = bundle_path(&format!("artifacts/{directory}"))?;
    if !root.root().try_exists(&group)? {
        return Ok(Vec::new());
    }
    let entries = root.root().list_entries(&group)?;
    Ok(entries
        .into_iter()
        .filter(|entry| entry.kind == crate::local_store::MemberKind::File && entry.name.ends_with(".preserves"))
        .map(|entry| (entry.name, entry.path))
        .collect())
}
