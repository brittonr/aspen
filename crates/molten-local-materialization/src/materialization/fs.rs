use std::io::Read;
use std::io::Write;

use cap_fs_ext::OpenOptionsFollowExt;

use super::*;

pub(super) fn validate_path(value: &str, max_path_bytes: usize) -> molten_node_host::error::Result<()> {
    if value.is_empty() {
        return Err(invalid("materialization member path cannot be empty"));
    }
    if value.len() > max_path_bytes {
        return Err(invalid("materialization member path exceeds configured byte bound"));
    }
    let has_edge_slash = value.starts_with('/') || value.ends_with('/');
    let has_ambiguous_separator = ["//", "\\", "\0", "://"].iter().any(|token| value.contains(token));
    if has_edge_slash || has_ambiguous_separator {
        return Err(invalid("materialization member path is absolute or separator-ambiguous"));
    }
    let bytes = value.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':') {
        return Err(invalid("materialization member path has a platform prefix"));
    }
    for segment in value.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(invalid("materialization member path contains an unsafe component"));
        }
    }
    for component in std::path::Path::new(value).components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return Err(invalid("materialization member path must be relative and normalized"));
        }
    }
    Ok(())
}

pub(super) fn create_staging_root(
    dir: &cap_std::fs::Dir,
    stage_path: &std::path::Path,
) -> molten_node_host::error::Result<()> {
    match entry_kind(dir, std::path::Path::new(STAGING_DIRECTORY))? {
        None => dir.create_dir(STAGING_DIRECTORY).map_err(molten_node_host::error::Failure::from)?,
        Some(MemberKind::Directory) => {}
        Some(_) => return Err(invalid("materialization staging root must be a real directory")),
    }
    ensure_no_symlink_components(dir, stage_path.parent())?;
    dir.create_dir(stage_path).map_err(molten_node_host::error::Failure::from)?;
    create_directory_tree(dir, Some(&stage_path.join(STAGING_TREE_DIRECTORY)))?;
    Ok(())
}

pub(super) fn create_directory_tree(
    dir: &cap_std::fs::Dir,
    path: Option<&std::path::Path>,
) -> molten_node_host::error::Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let mut current = std::path::PathBuf::new();
    for component in path.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(invalid("capability directory creation received a non-relative component"));
        };
        current.push(component);
        match entry_kind(dir, &current)? {
            None => dir.create_dir(&current).map_err(molten_node_host::error::Failure::from)?,
            Some(MemberKind::Directory) => {}
            Some(_) => return Err(invalid("materialization parent is a symlink or non-directory entry")),
        }
    }
    Ok(())
}

pub(super) fn create_directory_tree_recording(
    dir: &cap_std::fs::Dir,
    path: Option<&std::path::Path>,
    created: &mut impl molten_preserves_core::bounded::VecSink<std::path::PathBuf>,
) -> molten_node_host::error::Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let mut current = std::path::PathBuf::new();
    for component in path.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(invalid("capability directory creation received a non-relative component"));
        };
        current.push(component);
        match entry_kind(dir, &current)? {
            None => {
                dir.create_dir(&current).map_err(molten_node_host::error::Failure::from)?;
                created.push_item(current.clone());
            }
            Some(MemberKind::Directory) => {}
            Some(_) => return Err(invalid("materialization parent is a symlink or non-directory entry")),
        }
    }
    Ok(())
}

pub(super) fn ensure_no_symlink_components(
    dir: &cap_std::fs::Dir,
    path: Option<&std::path::Path>,
) -> molten_node_host::error::Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let mut current = std::path::PathBuf::new();
    for component in path.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(invalid("materialization parent check received a non-relative component"));
        };
        current.push(component);
        match entry_kind(dir, &current)? {
            None => return Ok(()),
            Some(MemberKind::Directory) => {}
            Some(_) => return Err(invalid("materialization parent is a symlink or non-directory entry")),
        }
    }
    Ok(())
}

pub(super) fn entry_kind(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
) -> molten_node_host::error::Result<Option<MemberKind>> {
    match dir.symlink_metadata(path) {
        Ok(metadata) => Ok(Some(member_kind(&metadata.file_type()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(molten_node_host::error::Failure::from(error)),
    }
}

fn member_kind(file_type: &cap_std::fs::FileType) -> MemberKind {
    if file_type.is_file() {
        MemberKind::RegularFile
    } else if file_type.is_dir() {
        MemberKind::Directory
    } else {
        link_kind(file_type)
    }
}

fn link_kind(file_type: &cap_std::fs::FileType) -> MemberKind {
    if file_type.is_symlink() {
        MemberKind::Symlink
    } else {
        MemberKind::Special
    }
}

pub(super) fn write_create_new(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
    bytes: &[u8],
) -> molten_node_host::error::Result<()> {
    ensure_no_symlink_components(dir, path.parent())?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.write(true).create_new(true).follow(cap_fs_ext::FollowSymlinks::No);
    let mut file = dir.open_with(path, &options).map_err(molten_node_host::error::Failure::from)?;
    file.write_all(bytes).map_err(molten_node_host::error::Failure::from)?;
    file.flush().map_err(molten_node_host::error::Failure::from)
}

pub(super) fn read_regular_file_bounded(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
    max_bytes: u64,
) -> molten_node_host::error::Result<Vec<u8>> {
    ensure_no_symlink_components(dir, path.parent())?;
    if entry_kind(dir, path)? != Some(MemberKind::RegularFile) {
        return Err(invalid("materialization read target must be a regular file"));
    }
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    let mut file = dir.open_with(path, &options).map_err(molten_node_host::error::Failure::from)?;
    read_bounded(&mut file, max_bytes)
}

pub(super) fn read_bounded(reader: &mut impl Read, max_bytes: u64) -> molten_node_host::error::Result<Vec<u8>> {
    let read_limit_bytes = max_bytes.checked_add(1).ok_or_else(|| invalid("materialization read bound overflow"))?;
    let mut bytes = Vec::new();
    reader
        .take(read_limit_bytes)
        .read_to_end(&mut bytes)
        .map_err(molten_node_host::error::Failure::from)?;
    if u64::try_from(bytes.len()).map_err(|_| invalid("materialization read size does not fit u64"))? > max_bytes {
        return Err(invalid("materialization read exceeded configured byte bound"));
    }
    Ok(bytes)
}

pub(super) struct PublicationState {
    pub(super) final_path: std::path::PathBuf,
    pub(super) backup_path: Option<std::path::PathBuf>,
    pub(super) published: bool,
}

fn restore_current_backup(dir: &cap_std::fs::Dir, state: &PublicationState) -> molten_node_host::error::Result<()> {
    let Some(backup) = state.backup_path.as_ref() else {
        return Ok(());
    };
    dir.rename(backup, dir, &state.final_path).map_err(molten_node_host::error::Failure::from)
}

pub(super) fn setup_failure(
    dir: &cap_std::fs::Dir,
    created_directories: &[std::path::PathBuf],
    primary: molten_node_host::error::Failure,
) -> molten_node_host::error::Failure {
    match rollback_created_directories(dir, created_directories) {
        Ok(()) => primary,
        Err(rollback) => invalid(format!(
            "materialization publication setup failed: {primary}; directory rollback failed: {rollback}"
        )),
    }
}

pub(super) fn publication_failure(
    dir: &cap_std::fs::Dir,
    current: &PublicationState,
    prior: &[PublicationState],
    created_directories: &[std::path::PathBuf],
    primary: molten_node_host::error::Failure,
) -> molten_node_host::error::Failure {
    let current_result = restore_current_backup(dir, current);
    let prior_result = rollback_publication(dir, prior);
    let directory_result = rollback_created_directories(dir, created_directories);
    match (current_result, prior_result, directory_result) {
        (Ok(()), Ok(()), Ok(())) => primary,
        (current, prior, directories) => invalid(format!(
            "materialization publication failed: {primary}; current rollback: {current:?}; prior rollback: {prior:?}; directory rollback: {directories:?}"
        )),
    }
}

pub(super) fn rollback_failure(
    dir: &cap_std::fs::Dir,
    states: &[PublicationState],
    created_directories: &[std::path::PathBuf],
    primary: molten_node_host::error::Failure,
) -> molten_node_host::error::Failure {
    let publication_result = rollback_publication(dir, states);
    let directory_result = rollback_created_directories(dir, created_directories);
    match (publication_result, directory_result) {
        (Ok(()), Ok(())) => primary,
        (publication, directories) => invalid(format!(
            "materialization verification failed: {primary}; publication rollback: {publication:?}; directory rollback: {directories:?}"
        )),
    }
}

fn rollback_created_directories(
    dir: &cap_std::fs::Dir,
    created_directories: &[std::path::PathBuf],
) -> molten_node_host::error::Result<()> {
    let mut diagnostics = Vec::with_capacity(created_directories.len());
    for directory in created_directories.iter().rev() {
        match dir.remove_dir(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => diagnostics.push(format!("remove directory {}: {error}", directory.display())),
        }
    }
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(invalid(format!("materialization directory rollback failed: {}", diagnostics.join("; "))))
    }
}

fn rollback_publication(dir: &cap_std::fs::Dir, states: &[PublicationState]) -> molten_node_host::error::Result<()> {
    // Each publication state reports at most one remove and one restore failure.
    const DIAGNOSTICS_PER_STATE: usize = 2;
    let mut diagnostics = Vec::with_capacity(states.len().saturating_mul(DIAGNOSTICS_PER_STATE));
    for state in states.iter().rev() {
        if state.published {
            match dir.remove_file(&state.final_path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => diagnostics.push(format!("remove {}: {error}", state.final_path.display())),
            }
        }
        if let Some(backup) = state.backup_path.as_ref()
            && let Err(error) = dir.rename(backup, dir, &state.final_path)
        {
            diagnostics.push(format!("restore {}: {error}", state.final_path.display()));
        }
    }
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(invalid(format!("materialization rollback failed: {}", diagnostics.join("; "))))
    }
}

pub(super) fn invalid(message: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(message.into())
}
