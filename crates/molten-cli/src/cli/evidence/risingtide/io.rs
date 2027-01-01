//! Fail-closed filesystem validation, bounded JSON reading, and atomic staging writes for
//! `molten rising-tide`.

pub(super) fn validate_rising_tide_subdir(
    state_root: &std::path::Path,
    leaf_subdir: &str,
) -> molten::failures::Result<std::path::PathBuf> {
    let rt_dir = state_root.join(super::input::RISING_TIDE_DIR);
    crate::app::shared::safefs::check_optional_regular_dir(&rt_dir, "rising-tide")?;
    let leaf = rt_dir.join(leaf_subdir);
    crate::app::shared::safefs::check_optional_regular_dir(&leaf, leaf_subdir)?;
    Ok(leaf)
}

const MAX_DIR_ENTRIES: usize = 65_536;

pub(super) fn list_envelope_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    crate::app::shared::safefs::list_envelope_files(dir, MAX_DIR_ENTRIES, "legacy JSON receipt")
}

pub(super) fn list_json_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::with_capacity(MAX_DIR_ENTRIES.min(256));
    let mut visited: usize = 0;
    for entry in std::fs::read_dir(dir).map_err(molten::failures::Failure::from)? {
        visited = visited.saturating_add(1);
        if visited > MAX_DIR_ENTRIES || out.len() >= MAX_DIR_ENTRIES {
            return Err(crate::app::shared::safefs::invalid(format!(
                "directory {} exceeds {MAX_DIR_ENTRIES} entry bound",
                dir.display()
            )));
        }
        let entry = entry.map_err(molten::failures::Failure::from)?;
        let file_type = entry.file_type().map_err(molten::failures::Failure::from)?;
        if file_type.is_symlink() {
            return Err(crate::app::shared::safefs::invalid(format!(
                "unexpected symlink in {}: {}",
                dir.display(),
                entry.path().display()
            )));
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(crate::app::shared::safefs::invalid(format!("non-UTF-8 file name in {}", dir.display())));
        };
        if name.starts_with('.') || !name.ends_with(".json") {
            continue;
        }
        if !file_type.is_file() {
            return Err(crate::app::shared::safefs::invalid(format!(
                "expected regular file for JSON artifact {}",
                entry.path().display()
            )));
        }
        out.push(entry.path());
    }
    Ok(out)
}

pub(super) fn read_bounded_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> molten::failures::Result<T> {
    let file = crate::app::shared::safefs::open_regular_nofollow_readonly(path, "JSON artifact")?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, super::input::MAX_JSON_FILE_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > super::input::MAX_JSON_FILE_BYTES {
        return Err(crate::app::shared::safefs::invalid(format!(
            "JSON file {} exceeds {} byte bound",
            path.display(),
            super::input::MAX_JSON_FILE_BYTES
        )));
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("parse JSON {}: {error}", path.display())))
}
