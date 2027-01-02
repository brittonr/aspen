//! Generation-fenced Rising-Tide schedule management (`schedule-set` and `schedule-due`).

fn read_next_schedule_fence(
    schedule_path: &std::path::Path,
    schedule_id: &str,
) -> molten::failures::Result<(u64, Option<String>, Option<String>)> {
    match std::fs::symlink_metadata(schedule_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "schedule path {} must be a regular file, not a symlink",
                    schedule_path.display()
                )));
            }
            let existing: molten::rising_tide::RisingTideSchedule = super::io::read_bounded_json(schedule_path)?;
            if existing.schedule_id != schedule_id {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "existing schedule file `{schedule_id}.json` schedule_id `{}` does not match filename stem",
                    existing.schedule_id
                )));
            }
            let next_fence = existing.generation_fence.checked_add(1).ok_or_else(|| {
                crate::app::shared::safefs::invalid(format!("schedule `{schedule_id}` generation_fence overflow"))
            })?;
            Ok((next_fence, existing.last_claimed_by, existing.last_receipt_blake3))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((1, None, None)),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

fn print_schedule_set_output(
    schedule_path: &std::path::Path,
    schedule: molten::rising_tide::RisingTideSchedule,
    as_json: bool,
) -> molten::failures::Result<()> {
    if as_json {
        let output = super::input::ScheduleSetOutput {
            path: schedule_path.display().to_string(),
            schedule,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize schedule-set output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "rising-tide schedule-set schedule_id={} profile={} generation_fence={} next_due_unix_secs={} path={}",
            schedule.schedule_id,
            schedule.profile,
            schedule.generation_fence,
            schedule.next_due_unix_secs,
            schedule_path.display()
        );
    }
    Ok(())
}

pub(super) fn run_schedule_set(args: super::input::ScheduleSetArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    validate_schedule_id_filename(&args.schedule_id)?;
    let sched_dir = super::io::validate_rising_tide_subdir(&args.state_root, super::input::SCHEDULES_SUBDIR)?;
    std::fs::create_dir_all(&sched_dir).map_err(molten::failures::Failure::from)?;
    super::io::validate_rising_tide_subdir(&args.state_root, super::input::SCHEDULES_SUBDIR)?;
    let _lock = acquire_schedule_lock(&sched_dir)?;

    let schedule_path = sched_dir.join(format!("{}.json", args.schedule_id));
    let (generation_fence, last_claimed_by, last_receipt_blake3) =
        read_next_schedule_fence(&schedule_path, &args.schedule_id)?;
    let next_due_unix_secs = match args.next_due_unix {
        Some(ts) => ts,
        None => crate::app::shared::safefs::current_unix_secs()?,
    };

    let schedule = molten::rising_tide::RisingTideSchedule {
        schema: String::from(molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA),
        schedule_id: args.schedule_id,
        profile: args.profile,
        required_verify_kvm: args.require_verify_kvm,
        required_arch: args.require_arch,
        interval_secs: args.interval_secs,
        generation_fence,
        next_due_unix_secs,
        last_claimed_by,
        last_receipt_blake3,
    };
    schedule
        .validate()
        .map_err(|error| crate::app::shared::safefs::invalid(format!("invalid schedule: {error}")))?;

    let mut rendered_file = serde_json::to_string_pretty(&schedule)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize schedule: {error}")))?;
    rendered_file.push('\n');
    crate::app::shared::safefs::write_atomic(&schedule_path, rendered_file.as_bytes())?;
    print_schedule_set_output(&schedule_path, schedule, args.json)
}

fn persist_claimed_schedules(
    sched_dir: &std::path::Path,
    due: &[molten::rising_tide::RisingTideSchedule],
    host_caps: &molten::rising_tide::HostCapabilityProfile,
    now_unix_secs: u64,
) -> molten::failures::Result<Vec<molten::rising_tide::RisingTideSchedule>> {
    let mut claimed_schedules = Vec::with_capacity(due.len());
    for schedule in due {
        let claimed =
            molten::rising_tide::claim_schedule_window(schedule, host_caps, now_unix_secs).map_err(|error| {
                crate::app::shared::safefs::invalid(format!(
                    "failed to claim schedule `{}`: {error}",
                    schedule.schedule_id
                ))
            })?;
        validate_schedule_id_filename(&claimed.schedule_id)?;
        let schedule_path = sched_dir.join(format!("{}.json", claimed.schedule_id));
        let mut rendered = serde_json::to_string_pretty(&claimed)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize claimed schedule: {error}")))?;
        rendered.push('\n');
        crate::app::shared::safefs::write_atomic(&schedule_path, rendered.as_bytes())?;
        claimed_schedules.push(claimed);
    }
    Ok(claimed_schedules)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum OutputFormat {
    Json,
    Text,
}

fn print_schedule_due_output(
    output: super::input::ScheduleDueOutput,
    format: OutputFormat,
) -> molten::failures::Result<()> {
    match format {
        OutputFormat::Json => {
            let rendered = serde_json::to_string_pretty(&output).map_err(|error| {
                crate::app::shared::safefs::invalid(format!("serialize schedule-due output: {error}"))
            })?;
            println!("{rendered}");
        }
        OutputFormat::Text => {
            let evaluation = &output.evaluation;
            println!(
                "rising-tide schedule-due host={} arch={} now_unix={} due={} skipped={} claimed={}",
                evaluation.host,
                evaluation.arch,
                evaluation.now_unix_secs,
                evaluation.due.len(),
                evaluation.skipped.len(),
                output.claimed
            );
            for item in &evaluation.due {
                println!(
                    "  DUE schedule_id={} profile={} fence={} next_due={}",
                    item.schedule_id, item.profile, item.generation_fence, item.next_due_unix_secs
                );
            }
            for item in &evaluation.skipped {
                println!(
                    "  SKIP schedule_id={} profile={} reason={:?} detail={}",
                    item.schedule_id, item.profile, item.reason, item.detail
                );
            }
        }
    }
    Ok(())
}

pub(super) fn run_schedule_due(args: super::input::ScheduleDueArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    let sched_dir = super::io::validate_rising_tide_subdir(&args.state_root, super::input::SCHEDULES_SUBDIR)?;
    let now_unix_secs = match args.now_unix {
        Some(ts) => ts,
        None => crate::app::shared::safefs::current_unix_secs()?,
    };
    if let Some(ref generation) = args.generation_blake3 {
        molten::rising_tide::validate_blake3_hex(
            generation,
            molten_preserves_core::view::FieldLabel("generation_blake3"),
        )
        .map_err(|error| crate::app::shared::safefs::invalid(format!("{error}")))?;
    }

    let host_caps = molten::rising_tide::HostCapabilityProfile {
        host: args.host,
        arch: args.arch,
        verify_kvm: args.verify_kvm,
        dev_kvm_present: args.dev_kvm_present,
        lan_ip: args.lan_ip,
        generation_blake3: args.generation_blake3,
    };

    let _lock = if args.claim {
        std::fs::create_dir_all(&sched_dir).map_err(molten::failures::Failure::from)?;
        super::io::validate_rising_tide_subdir(&args.state_root, super::input::SCHEDULES_SUBDIR)?;
        Some(acquire_schedule_lock(&sched_dir)?)
    } else {
        None
    };

    let schedules = load_schedules(&sched_dir)?;
    let mut evaluation = molten::rising_tide::evaluate_due_schedules(&schedules, &host_caps, now_unix_secs);
    if args.claim && !evaluation.due.is_empty() {
        evaluation.due = persist_claimed_schedules(&sched_dir, &evaluation.due, &host_caps, now_unix_secs)?;
    }
    let output = super::input::ScheduleDueOutput {
        claimed: args.claim,
        evaluation,
    };
    let output_format = if args.json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    print_schedule_due_output(output, output_format)
}

#[cfg(test)]
pub(super) fn schedules_dir(state_root: &std::path::Path) -> std::path::PathBuf {
    state_root.join(super::input::RISING_TIDE_DIR).join(super::input::SCHEDULES_SUBDIR)
}

fn load_schedules(dir: &std::path::Path) -> molten::failures::Result<Vec<molten::rising_tide::RisingTideSchedule>> {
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
    let mut paths = super::io::list_json_files(dir)?;
    paths.sort();
    let mut schedules = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| {
            crate::app::shared::safefs::invalid(format!("non-UTF-8 schedule filename: {}", path.display()))
        })?;
        let schedule: molten::rising_tide::RisingTideSchedule = super::io::read_bounded_json(&path)?;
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
    Ok(schedules)
}

fn acquire_schedule_lock(sched_dir: &std::path::Path) -> molten::failures::Result<std::fs::File> {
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
    Ok(file)
}

fn validate_schedule_id_filename(schedule_id: &str) -> molten::failures::Result<()> {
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
