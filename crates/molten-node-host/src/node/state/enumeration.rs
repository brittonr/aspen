pub(super) fn entry_kind(file_type: &cap_std::fs::FileType) -> super::authority::EntryKind {
    if file_type.is_file() {
        super::authority::EntryKind::RegularFile
    } else if file_type.is_dir() {
        super::authority::EntryKind::Directory
    } else if file_type.is_symlink() {
        super::authority::EntryKind::Symlink
    } else {
        super::authority::EntryKind::Other
    }
}

pub(super) fn list_entries(
    dir: &cap_std::fs::Dir,
    root: &std::sync::Arc<super::authority::Inner>,
    namespace: super::authority::NamespaceKind,
    scope: &std::path::Path,
) -> crate::error::Result<Vec<super::namespace::Entry>> {
    let mut entries = Vec::new();
    for entry_result in dir.read_dir(".").map_err(crate::error::Failure::from)? {
        let entry = entry_result.map_err(crate::error::Failure::from)?;
        if entries.len() >= super::MAX_NODE_STATE_ENTRIES {
            return Err(super::invalid(format!(
                "node state entry count exceeds maximum {}",
                super::MAX_NODE_STATE_ENTRIES
            )));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| super::invalid("node state entry name must be valid UTF-8"))?;
        // Publication stages and locks are internal artifacts, never namespace entries.
        if super::publication::is_stage(&name) {
            continue;
        }
        let path = super::locator::RelativePath::parse(&name)?;
        entries.push(super::namespace::Entry {
            root: std::sync::Arc::clone(root),
            namespace,
            scope: scope.to_path_buf(),
            name,
            path,
            kind: entry_kind(&entry.file_type().map_err(crate::error::Failure::from)?),
        });
    }
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    debug_assert!(entries.len() <= super::MAX_NODE_STATE_ENTRIES);
    debug_assert!(entries.windows(2).all(|pair| pair[0].name <= pair[1].name));
    Ok(entries)
}

pub(super) fn validate_write_size(bytes: &[u8], max_bytes: u64) -> crate::error::Result<()> {
    let byte_count =
        u64::try_from(bytes.len()).map_err(|_| super::invalid("node state write length conversion overflow"))?;
    if byte_count > max_bytes {
        Err(super::invalid(format!("node state write size {byte_count} exceeds maximum {max_bytes}")))
    } else {
        Ok(())
    }
}
