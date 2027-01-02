use super::*;

#[octet::sealed_enum]
enum ScanDir<'a> {
    Root(&'a cap_std::fs::Dir),
    Child(cap_std::fs::Dir),
}

impl ScanDir<'_> {
    fn as_dir(&self) -> &cap_std::fs::Dir {
        match self {
            Self::Root(dir) => dir,
            Self::Child(dir) => dir,
        }
    }
}

struct DirScanFrame<'a> {
    dir: ScanDir<'a>,
    prefix: String,
    depth: usize,
    entries: std::vec::IntoIter<(String, cap_std::fs::FileType)>,
}

fn read_sorted_dir_entries(dir: &cap_std::fs::Dir, prefix: &str) -> Result<Vec<(String, cap_std::fs::FileType)>> {
    let mut entries = Vec::with_capacity(64);
    for entry in dir.entries().map_err(|error| Failure::invalid_harness(format!("read dir `{prefix}`: {error}")))? {
        if entries.len() >= MAX_SCAN_DIR_ENTRIES {
            return Err(Failure::invalid_harness("self-referential pubkey scan exceeded directory entry bound"));
        }
        let entry = entry.map_err(|error| Failure::invalid_harness(format!("dir entry `{prefix}`: {error}")))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "target" || name == ".git" {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| Failure::invalid_harness(format!("file type `{name}`: {error}")))?;
        entries.push((name, file_type));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

pub(super) fn scan_dir_bounded(
    root: &cap_std::fs::Dir,
    files_scanned: &mut u64,
    findings: &mut FindingSink,
) -> Result<()> {
    let max_stack = MAX_SCAN_DIR_DEPTH.saturating_add(1);
    let mut stack = Vec::with_capacity(max_stack);
    let root_entries = read_sorted_dir_entries(root, "")?;
    stack.push(DirScanFrame {
        dir: ScanDir::Root(root),
        prefix: String::new(),
        depth: 0,
        entries: root_entries.into_iter(),
    });

    while !stack.is_empty() {
        let stack_len = stack.len();
        let Some(frame) = stack.last_mut() else {
            break;
        };
        let Some((name, file_type)) = frame.entries.next() else {
            stack.pop();
            continue;
        };
        let rel_path = if frame.prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{name}", frame.prefix)
        };
        if file_type.is_dir() {
            let next_depth = frame.depth.saturating_add(1);
            if next_depth > MAX_SCAN_DIR_DEPTH || stack_len >= max_stack {
                return Err(Failure::invalid_harness("self-referential pubkey scan exceeded directory depth bound"));
            }
            let child = frame
                .dir
                .as_dir()
                .open_dir(&name)
                .map_err(|error| Failure::invalid_harness(format!("open dir `{rel_path}`: {error}")))?;
            let child_entries = read_sorted_dir_entries(&child, &rel_path)?;
            stack.push(DirScanFrame {
                dir: ScanDir::Child(child),
                prefix: rel_path,
                depth: next_depth,
                entries: child_entries.into_iter(),
            });
        } else if file_type.is_file() && name.ends_with(RUST_SOURCE_EXTENSION) {
            if *files_scanned >= usize_to_u64(MAX_SCAN_RUST_FILES) {
                return Err(Failure::invalid_harness("self-referential pubkey scan exceeded file count bound"));
            }
            let source = frame
                .dir
                .as_dir()
                .read_to_string(&name)
                .map_err(|error| Failure::invalid_harness(format!("read `{rel_path}`: {error}")))?;
            *files_scanned = files_scanned.saturating_add(1);
            findings.extend(lint_rust_source_for_self_referential_pubkey(RustSourceUnit {
                file_label: &rel_path,
                source: &source,
            }));
        }
    }
    debug_assert!(stack.is_empty());
    debug_assert!(*files_scanned <= usize_to_u64(MAX_SCAN_RUST_FILES));
    Ok(())
}
