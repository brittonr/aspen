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
    debug_assert!(out.len() <= MAX_DIR_ENTRIES, "listed JSON files must stay within MAX_DIR_ENTRIES");
    debug_assert!(
        out.iter().all(|path| path.extension().and_then(std::ffi::OsStr::to_str) == Some("json")),
        "all listed JSON files must have .json extension"
    );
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

pub(super) fn load_schedules(
    dir: &std::path::Path,
) -> molten::failures::Result<Vec<molten::rising_tide::RisingTideSchedule>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "schedules directory `{}` must be a regular directory",
                    dir.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = list_json_files(dir)?;
    paths.sort();
    let mut schedules = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| {
            crate::app::shared::safefs::invalid(format!("non-UTF-8 schedule filename: {}", path.display()))
        })?;
        let schedule: molten::rising_tide::RisingTideSchedule = read_bounded_json(&path)?;
        if schedule.schedule_id != stem {
            return Err(crate::app::shared::safefs::invalid(format!(
                "schedule file `{stem}.json` schedule_id `{}` does not match filename stem",
                schedule.schedule_id
            )));
        }
        if !seen_ids.insert(schedule.schedule_id.clone()) {
            return Err(crate::app::shared::safefs::invalid(format!(
                "duplicate schedule_id `{}` in schedules directory",
                schedule.schedule_id
            )));
        }
        schedules.push(schedule);
    }
    debug_assert_eq!(schedules.len(), seen_ids.len(), "loaded schedules must have unique ids");
    debug_assert!(schedules.iter().all(|s| !s.schedule_id.is_empty()), "loaded schedules must have non-empty ids");
    Ok(schedules)
}

pub(super) fn acquire_schedule_lock(sched_dir: &std::path::Path) -> molten::failures::Result<std::fs::File> {
    let lock_path = sched_dir.join(super::input::CLAIM_LOCK_FILE);
    let owned_fd = rustix::fs::open(
        &lock_path,
        rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .map_err(|error| {
        crate::app::shared::safefs::invalid(format!("open schedule lock {}: {error}", lock_path.display()))
    })?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(crate::app::shared::safefs::invalid(format!(
            "schedule lock `{}` must be a regular file",
            lock_path.display()
        )));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive).map_err(|error| {
        crate::app::shared::safefs::invalid(format!("acquire schedule lock {}: {error}", lock_path.display()))
    })?;
    debug_assert!(meta.is_file(), "acquired schedule lock must be a regular file");
    debug_assert!(lock_path.exists(), "schedule lock file must exist while held");
    Ok(file)
}

pub(super) fn validate_schedule_id_filename(schedule_id: &str) -> molten::failures::Result<()> {
    let has_path_hazard = schedule_id == "." || schedule_id == ".." || schedule_id.starts_with('.');
    let has_valid_chars = !schedule_id.is_empty()
        && !schedule_id.contains("..")
        && schedule_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if has_path_hazard || !has_valid_chars {
        return Err(crate::app::shared::safefs::invalid(format!(
            "invalid schedule_id `{schedule_id}`: must contain only [A-Za-z0-9._-] without leading dot or path traversal"
        )));
    }
    Ok(())
}
