use super::super::*;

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

pub(in super::super) fn read_observed_member(root: &cap_std::fs::Dir, path: &str) -> Outcome<Vec<u8>> {
    use std::io::Read;
    let mut file = open_observed_member(root, std::path::Path::new(path))?;
    let before = file.metadata().map_err(molten::failures::Failure::from)?;
    if before.len() > molten::node_state::MAX_NODE_STATE_FILE_BYTES {
        return Err(molten::failures::Failure::invalid_harness("observed member byte bound exceeded"));
    }
    let capacity_bytes = usize::try_from(before.len().saturating_add(1))
        .map_err(|_| molten::failures::Failure::invalid_harness("observed member size overflow"))?;
    let mut bytes = Vec::with_capacity(capacity_bytes);
    (&mut file)
        .take(before.len().saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    let after = file.metadata().map_err(molten::failures::Failure::from)?;
    if u64::try_from(bytes.len()).ok() != Some(before.len()) || !has_same_observed_metadata(&before, &after) {
        return Err(molten::failures::Failure::invalid_harness("member changed during observation"));
    }
    debug_assert_eq!(bytes.len() as u64, before.len());
    debug_assert!(bytes.len() as u64 <= molten::node_state::MAX_NODE_STATE_FILE_BYTES);
    Ok(bytes)
}

pub(super) fn read_observed_preserves(root: &cap_std::fs::Dir, path: &str) -> Outcome<preserves::IOValue> {
    let text = String::from_utf8(read_observed_member(root, path)?)
        .map_err(|_| molten::failures::Failure::invalid_harness("observed Preserves is not UTF-8"))?;
    molten::codec::parse_text(&text)
}

pub(in super::super) fn hash_observed_member(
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
    let mut reader = (&mut file).take(before.len().saturating_add(1));
    let mut total = 0u64;
    loop {
        let read = reader.read(block).map_err(molten::failures::Failure::from)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(
            u64::try_from(read).map_err(|_| molten::failures::Failure::invalid_harness("read size overflow"))?,
        );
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
    debug_assert_eq!(total, before.len());
    debug_assert!(total <= maximum);
    Ok((hasher.finalize(), after))
}

pub(super) fn has_same_observed_metadata(left: &cap_std::fs::Metadata, right: &cap_std::fs::Metadata) -> bool {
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
