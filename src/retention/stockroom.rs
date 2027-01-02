//! The capability-rooted retention store: the on-disk layout, reads, and writes behind the kernel
//! read port.

const STORE_DIR: &str = "retention";
const MAX_REF_FILE_NAME: u64 = 128;

/// Opens the retention store under `root` with node-state capabilities.
pub fn open_capability_retention_root(
    root: &std::path::Path,
) -> crate::failures::Result<super::CapabilityRetentionRoot> {
    crate::local_store::RetentionStoreRoot::open(root)
}

/// The kernel read port over one capability retention root.
pub(super) struct Shelf<'a>(pub(super) &'a super::CapabilityRetentionRoot);

impl molten_retention_core::port::Store for Shelf<'_> {
    type Error = crate::failures::Failure;
    type Entry = crate::local_store::Locator;

    fn read_value(
        &self,
        directory: molten_retention_core::port::Directory,
        reference: &str,
    ) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
        read_packed(self.0, &ref_path(directory, reference)?)
    }

    fn list_entries(
        &self,
        directory: molten_retention_core::port::Directory,
    ) -> crate::failures::Result<Vec<crate::local_store::Locator>> {
        let path = store_path(directory.as_str())?;
        if !self.0.root().try_exists(&path)? {
            return Ok(Vec::new());
        }
        let entries = self.0.root().list_entries(&path)?;
        Ok(entries
            .into_iter()
            .filter(|entry| entry.kind == crate::local_store::MemberKind::File)
            .map(|entry| entry.path)
            .collect())
    }

    fn read_entry(
        &self,
        entry: &crate::local_store::Locator,
    ) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
        read_packed(self.0, entry)
    }
}

/// Creates every store directory.
pub(super) fn ensure_store(root: &super::CapabilityRetentionRoot) -> crate::failures::Result<()> {
    for directory in molten_retention_core::port::Directory::ALL {
        root.root().create_dir_all(&store_path(directory.as_str())?)?;
    }
    Ok(())
}

/// The file name of the artifact stored under `reference` (`:` becomes `_`), in the retention
/// store and in an exported bundle.
pub(super) fn ref_file_name(reference: &str) -> crate::failures::Result<String> {
    molten_retention_core::guard::require_ref(
        reference,
        molten_preserves_core::view::FieldLabel("retention file ref"),
    )?;
    let name = reference.replace(':', "_");
    molten_preserves_core::bounded::ensure_count_at_most(name.len(), MAX_REF_FILE_NAME, "retention ref file name")?;
    Ok(name)
}

fn store_path(suffix: &str) -> crate::failures::Result<crate::local_store::Locator> {
    crate::local_store::Locator::parse(&format!("{STORE_DIR}/{suffix}"))
}

/// `retention/<directory>/<ref>.preserves`.
pub(super) fn ref_path(
    directory: molten_retention_core::port::Directory,
    reference: &str,
) -> crate::failures::Result<crate::local_store::Locator> {
    store_path(&format!("{}/{}.preserves", directory.as_str(), ref_file_name(reference)?))
}

fn read_packed(
    root: &super::CapabilityRetentionRoot,
    path: &crate::local_store::Locator,
) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    let text = root.root().read_to_string(path)?;
    crate::codec::packed_from_iovalue(&crate::codec::parse_text(&text)?)
}

/// Writes `value` as Preserves text under its directory and reference.
pub(super) fn write_artifact(
    root: &super::CapabilityRetentionRoot,
    directory: molten_retention_core::port::Directory,
    reference: &str,
    value: &molten_preserves_core::model::PackedValue,
) -> crate::failures::Result<()> {
    let path = ref_path(directory, reference)?;
    let text = crate::codec::to_text(&crate::codec::iovalue_from_packed(value)?)?;
    root.root().write(&path, text.as_bytes())
}

/// Removes the stored artifact under `directory` and `reference`.
pub(super) fn remove_artifact(
    root: &super::CapabilityRetentionRoot,
    directory: molten_retention_core::port::Directory,
    reference: &str,
) -> crate::failures::Result<()> {
    root.root().remove_file(&ref_path(directory, reference)?)
}
