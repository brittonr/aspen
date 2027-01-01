//! Whole-state-root file snapshots for byte-identity and write-volume checks.

pub(in super::super) type Files = std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>;

/// Regular files under `directory`, depth first; the state root is a shallow, test-owned tree.
fn regular_files(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut pending = Vec::with_capacity(16);
    pending.push(directory.to_path_buf());
    let mut files = Vec::with_capacity(16);
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("read state directory").flatten() {
            let kind = entry.file_type().expect("state entry type");
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                files.push(entry.path());
            }
        }
    }
    files
}

/// Every regular file under `root`, keyed by its state-relative path, with its bytes.
pub(in super::super) fn root_files(root: &std::path::Path) -> Files {
    regular_files(root)
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).expect("read state file");
            (path.strip_prefix(root).expect("state-relative path").to_path_buf(), bytes)
        })
        .collect()
}

/// Bytes of the files in `current` that are new or changed since `previous`. A rewrite with
/// identical bytes is not visible here.
pub(in super::super) fn changed_bytes(previous: &Files, current: &Files) -> u64 {
    current
        .iter()
        .filter(|(path, bytes)| previous.get(*path) != Some(*bytes))
        .map(|(_, bytes)| bytes.len() as u64)
        .sum()
}
