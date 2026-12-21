//! `molten rising-tide`: Aspen-owned Rising-Tide provenance receipt emission, generation-fenced
//! `fabric_time` schedules, 9-repo × 6-column capability matrix projection, and fail-closed world
//! promotion checks.

const DEFAULT_SIGNING_KEY_FILE: &str = "source-trust-signing.key";
const RISING_TIDE_DIR: &str = "rising-tide";
const RECEIPTS_SUBDIR: &str = "receipts";
const SCHEDULES_SUBDIR: &str = "schedules";
const CLAIM_LOCK_FILE: &str = ".claim.lock";
const DEFAULT_TTL_SECS: u64 = 86_400;
const MAX_SIGNING_KEY_BYTES: u64 = 256;
const MAX_JSON_FILE_BYTES: u64 = 1_048_576;

#[derive(Debug, clap::Args)]
pub(crate) struct EmitArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) repo: String,
    #[arg(long)]
    pub(crate) git_rev: String,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) arch: String,
    #[arg(long)]
    pub(crate) generation_blake3: String,
    #[arg(long)]
    pub(crate) provenance: molten::rising_tide::RisingTideProvenanceClass,
    #[arg(long)]
    pub(crate) status: molten::rising_tide::RisingTideStatus,
    #[arg(long = "non-claim", required = true)]
    pub(crate) non_claims: Vec<String>,
    #[arg(long)]
    pub(crate) profile: Option<String>,
    #[arg(long)]
    pub(crate) replay_digest: Option<String>,
    #[arg(long)]
    pub(crate) guest_closure: Option<String>,
    #[arg(long, default_value_t = DEFAULT_TTL_SECS)]
    pub(crate) ttl_secs: u64,
    #[arg(long, default_value_t = 0)]
    pub(crate) logical_tick: u64,
    #[arg(long)]
    pub(crate) recorded_at_unix: Option<u64>,
    #[arg(long)]
    pub(crate) signing_key: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ScheduleSetArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) schedule_id: String,
    #[arg(long)]
    pub(crate) profile: String,
    #[arg(long)]
    pub(crate) interval_secs: u64,
    #[arg(long)]
    pub(crate) require_verify_kvm: bool,
    #[arg(long)]
    pub(crate) require_arch: Option<String>,
    #[arg(long)]
    pub(crate) next_due_unix: Option<u64>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ScheduleDueArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) arch: String,
    #[arg(long)]
    pub(crate) verify_kvm: bool,
    #[arg(long)]
    pub(crate) dev_kvm_present: bool,
    #[arg(long)]
    pub(crate) lan_ip: Option<String>,
    #[arg(long)]
    pub(crate) generation_blake3: Option<String>,
    #[arg(long)]
    pub(crate) now_unix: Option<u64>,
    #[arg(long)]
    pub(crate) claim: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct MatrixArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long = "expected-rev")]
    pub(crate) expected_revs: Vec<String>,
    #[arg(long = "expected-gen")]
    pub(crate) expected_gens: Vec<String>,
    #[arg(long = "trusted-pubkey")]
    pub(crate) trusted_pubkeys: Vec<String>,
    #[arg(long)]
    pub(crate) now_unix: Option<u64>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct PromoteCheckArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) candidate_gen: String,
    #[arg(long = "require", required = true)]
    pub(crate) required_classes: Vec<molten::rising_tide::RisingTideProvenanceClass>,
    #[arg(long = "expected-rev")]
    pub(crate) expected_revs: Vec<String>,
    #[arg(long = "trusted-pubkey")]
    pub(crate) trusted_pubkeys: Vec<String>,
    #[arg(long)]
    pub(crate) break_glass: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) now_unix: Option<u64>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum RisingTideCommand {
    Emit(Box<EmitArgs>),
    ScheduleSet(ScheduleSetArgs),
    ScheduleDue(ScheduleDueArgs),
    Matrix(MatrixArgs),
    PromoteCheck(PromoteCheckArgs),
}

#[derive(Debug, serde::Serialize)]
struct EmitOutput {
    receipt_blake3: String,
    path: String,
    receipt: molten::rising_tide::RisingTideReceipt,
}

#[derive(Debug, serde::Serialize)]
struct ScheduleSetOutput {
    path: String,
    schedule: molten::rising_tide::RisingTideSchedule,
}

#[derive(Debug, serde::Serialize)]
struct ScheduleDueOutput {
    claimed: bool,
    evaluation: molten::rising_tide::ScheduleEvaluation,
}

pub(crate) fn run_rising_tide_command(command: RisingTideCommand) -> molten::failures::Result<()> {
    match command {
        RisingTideCommand::Emit(args) => run_emit(*args),
        RisingTideCommand::ScheduleSet(args) => run_schedule_set(args),
        RisingTideCommand::ScheduleDue(args) => run_schedule_due(args),
        RisingTideCommand::Matrix(args) => run_matrix(args),
        RisingTideCommand::PromoteCheck(args) => run_promote_check(args),
    }
}

fn run_emit(args: EmitArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    let receipts_path = validate_rising_tide_subdir(&args.state_root, RECEIPTS_SUBDIR)?;
    let key_path = args.signing_key.unwrap_or_else(|| args.state_root.join(DEFAULT_SIGNING_KEY_FILE));
    let signing_key = load_or_create_signing_key(&key_path)?;
    let recorded_at_unix_secs = match args.recorded_at_unix {
        Some(ts) => ts,
        None => current_unix_secs()?,
    };

    let mut receipt = molten::rising_tide::RisingTideReceipt {
        schema: String::from(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: args.repo,
        git_rev: args.git_rev,
        host: args.host,
        arch: args.arch,
        generation_blake3: args.generation_blake3,
        provenance_class: args.provenance,
        status: args.status,
        profile: args.profile,
        replay_digest_blake3: args.replay_digest,
        guest_image_closure_digest: args.guest_closure,
        non_claims: args.non_claims,
        recorded_at_unix_secs,
        fabric_logical_tick: args.logical_tick,
        ttl_secs: args.ttl_secs,
        signer_key_id: String::new(),
        signature_hex: String::new(),
    };
    receipt
        .sign_with_key(&signing_key)
        .map_err(|error| invalid(format!("failed to sign rising-tide receipt: {error}")))?;
    receipt
        .verify_signature_with_key(&signing_key.verifying_key())
        .map_err(|error| invalid(format!("self-verification of rising-tide receipt failed: {error}")))?;

    let receipt_blake3 = receipt.receipt_blake3();
    let receipt_path = receipts_path.join(format!("{receipt_blake3}.json"));
    let mut rendered_receipt = serde_json::to_string_pretty(&receipt)
        .map_err(|error| invalid(format!("serialize rising-tide receipt: {error}")))?;
    rendered_receipt.push('\n');
    write_atomic(&receipt_path, rendered_receipt.as_bytes())?;

    let output = EmitOutput {
        receipt_blake3,
        path: receipt_path.display().to_string(),
        receipt,
    };
    let rendered = if args.json {
        serde_json::to_string_pretty(&output)
    } else {
        serde_json::to_string(&output)
    }
    .map_err(|error| invalid(format!("serialize emit output: {error}")))?;
    println!("{rendered}");
    Ok(())
}

fn run_schedule_set(args: ScheduleSetArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    validate_schedule_id_filename(&args.schedule_id)?;
    let sched_dir = validate_rising_tide_subdir(&args.state_root, SCHEDULES_SUBDIR)?;
    std::fs::create_dir_all(&sched_dir).map_err(molten::failures::Failure::from)?;
    validate_rising_tide_subdir(&args.state_root, SCHEDULES_SUBDIR)?;
    let _lock = acquire_schedule_lock(&sched_dir)?;

    let schedule_path = sched_dir.join(format!("{}.json", args.schedule_id));
    let (generation_fence, last_claimed_by, last_receipt_blake3) = match std::fs::symlink_metadata(&schedule_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid(format!(
                    "schedule path {} must be a regular file, not a symlink",
                    schedule_path.display()
                )));
            }
            let existing: molten::rising_tide::RisingTideSchedule = read_bounded_json(&schedule_path)?;
            if existing.schedule_id != args.schedule_id {
                return Err(invalid(format!(
                    "existing schedule file `{}.json` schedule_id `{}` does not match filename stem",
                    args.schedule_id, existing.schedule_id
                )));
            }
            let next_fence = existing
                .generation_fence
                .checked_add(1)
                .ok_or_else(|| invalid(format!("schedule `{}` generation_fence overflow", args.schedule_id)))?;
            (next_fence, existing.last_claimed_by, existing.last_receipt_blake3)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (1, None, None),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    };

    let next_due_unix_secs = match args.next_due_unix {
        Some(ts) => ts,
        None => current_unix_secs()?,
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
    schedule.validate().map_err(|error| invalid(format!("invalid schedule: {error}")))?;

    let mut rendered_file =
        serde_json::to_string_pretty(&schedule).map_err(|error| invalid(format!("serialize schedule: {error}")))?;
    rendered_file.push('\n');
    write_atomic(&schedule_path, rendered_file.as_bytes())?;

    if args.json {
        let output = ScheduleSetOutput {
            path: schedule_path.display().to_string(),
            schedule,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| invalid(format!("serialize schedule-set output: {error}")))?;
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

fn run_schedule_due(args: ScheduleDueArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    let sched_dir = validate_rising_tide_subdir(&args.state_root, SCHEDULES_SUBDIR)?;
    let now_unix_secs = match args.now_unix {
        Some(ts) => ts,
        None => current_unix_secs()?,
    };
    if let Some(ref generation) = args.generation_blake3 {
        molten::rising_tide::validate_blake3_hex(generation, "generation_blake3")
            .map_err(|error| invalid(format!("{error}")))?;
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
        validate_rising_tide_subdir(&args.state_root, SCHEDULES_SUBDIR)?;
        Some(acquire_schedule_lock(&sched_dir)?)
    } else {
        None
    };

    let schedules = load_schedules(&sched_dir)?;
    let mut evaluation = molten::rising_tide::evaluate_due_schedules(&schedules, &host_caps, now_unix_secs);

    if args.claim && !evaluation.due.is_empty() {
        let mut claimed_schedules = Vec::with_capacity(evaluation.due.len());
        for schedule in &evaluation.due {
            let claimed = molten::rising_tide::claim_schedule_window(schedule, &host_caps, now_unix_secs)
                .map_err(|error| invalid(format!("failed to claim schedule `{}`: {error}", schedule.schedule_id)))?;
            validate_schedule_id_filename(&claimed.schedule_id)?;
            let schedule_path = sched_dir.join(format!("{}.json", claimed.schedule_id));
            let mut rendered = serde_json::to_string_pretty(&claimed)
                .map_err(|error| invalid(format!("serialize claimed schedule: {error}")))?;
            rendered.push('\n');
            write_atomic(&schedule_path, rendered.as_bytes())?;
            claimed_schedules.push(claimed);
        }
        evaluation.due = claimed_schedules;
    }

    if args.json {
        let output = ScheduleDueOutput {
            claimed: args.claim,
            evaluation,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| invalid(format!("serialize schedule-due output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "rising-tide schedule-due host={} arch={} now_unix={} due={} skipped={} claimed={}",
            evaluation.host,
            evaluation.arch,
            evaluation.now_unix_secs,
            evaluation.due.len(),
            evaluation.skipped.len(),
            args.claim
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
    Ok(())
}

fn run_matrix(args: MatrixArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    let receipts_path = validate_rising_tide_subdir(&args.state_root, RECEIPTS_SUBDIR)?;
    let now_unix_secs = match args.now_unix {
        Some(ts) => ts,
        None => current_unix_secs()?,
    };
    let expected_revs = parse_kv_pairs(&args.expected_revs, "expected-rev")?;
    let expected_gens = parse_kv_pairs(&args.expected_gens, "expected-gen")?;
    for (host, generation) in &expected_gens {
        molten::rising_tide::validate_blake3_hex(generation, "expected-gen")
            .map_err(|error| invalid(format!("invalid expected-gen for host `{host}`: {error}")))?;
    }
    let trusted_keys = resolve_trusted_pubkeys(&args.trusted_pubkeys)?;

    let (valid_receipts, tampered) = load_receipts(&receipts_path)?;
    let mut matrix = molten::rising_tide::project_fleet_capability_matrix_with_trusted_keys(
        &valid_receipts,
        &expected_revs,
        &expected_gens,
        now_unix_secs,
        &trusted_keys,
    );
    matrix.rejected_receipts.extend(tampered);

    if args.json {
        let rendered = serde_json::to_string_pretty(&matrix)
            .map_err(|error| invalid(format!("serialize matrix output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "rising-tide matrix evaluated_at={} rows={} cols={} rejected={}",
            matrix.evaluated_at_unix_secs,
            matrix.rows.len(),
            matrix.columns.len(),
            matrix.rejected_receipts.len()
        );
        for row in &matrix.rows {
            let states: Vec<String> = matrix
                .columns
                .iter()
                .map(|col| {
                    let state = row.cells.get(col).map(|cell| cell.state.as_str()).unwrap_or("not_recorded");
                    format!("{}={state}", col.as_str())
                })
                .collect();
            println!("  {:<12} {}", row.repo, states.join(" "));
        }
    }
    Ok(())
}

fn run_promote_check(args: PromoteCheckArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    let receipts_path = validate_rising_tide_subdir(&args.state_root, RECEIPTS_SUBDIR)?;
    let now_unix_secs = match args.now_unix {
        Some(ts) => ts,
        None => current_unix_secs()?,
    };
    let expected_revs = parse_kv_pairs(&args.expected_revs, "expected-rev")?;
    let trusted_keys = resolve_trusted_pubkeys(&args.trusted_pubkeys)?;
    let break_glass: Option<molten::rising_tide::HardwareBreakGlass> = match args.break_glass {
        Some(path) => {
            validate_no_traversal_or_symlink_path(&path, "break_glass")?;
            Some(read_bounded_json(&path)?)
        }
        None => None,
    };

    let (valid_receipts, tampered) = load_receipts(&receipts_path)?;
    let mut verdict = molten::rising_tide::evaluate_world_promotion_with_trusted_keys(
        &args.candidate_gen,
        &expected_revs,
        &args.required_classes,
        &valid_receipts,
        now_unix_secs,
        break_glass,
        &trusted_keys,
    );
    verdict.rejected_receipts.extend(tampered);

    let rendered = if args.json {
        serde_json::to_string_pretty(&verdict)
    } else {
        serde_json::to_string(&verdict)
    }
    .map_err(|error| invalid(format!("serialize promotion verdict: {error}")))?;
    println!("{rendered}");

    if verdict.allowed {
        Ok(())
    } else {
        Err(invalid(format!(
            "rising-tide world promotion denied for candidate {}: {}",
            verdict.candidate_generation_blake3,
            verdict.reasons.join("; ")
        )))
    }
}

#[cfg(test)]
fn schedules_dir(state_root: &std::path::Path) -> std::path::PathBuf {
    state_root.join(RISING_TIDE_DIR).join(SCHEDULES_SUBDIR)
}

fn validate_no_traversal_or_symlink_path(path: &std::path::Path, label: &str) -> molten::failures::Result<()> {
    if path.as_os_str().is_empty() {
        return Err(invalid(format!("{label} path must not be empty")));
    }
    for component in path.components() {
        if matches!(component, std::path::Component::ParentDir) {
            return Err(invalid(format!("{label} path `{}` must not contain `..` path traversal", path.display())));
        }
    }
    let mut current = std::path::PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(invalid(format!(
                        "{label} path component `{}` must not be a symlink",
                        current.display()
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(molten::failures::Failure::from(error)),
        }
    }
    Ok(())
}

fn validate_clean_state_root(state_root: &std::path::Path) -> molten::failures::Result<()> {
    validate_no_traversal_or_symlink_path(state_root, "state_root")?;
    match std::fs::symlink_metadata(state_root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!(
                    "state_root `{}` must be a regular directory, not a symlink or file",
                    state_root.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    Ok(())
}

fn validate_rising_tide_subdir(
    state_root: &std::path::Path,
    leaf_subdir: &str,
) -> molten::failures::Result<std::path::PathBuf> {
    let rt_dir = state_root.join(RISING_TIDE_DIR);
    check_optional_regular_dir(&rt_dir, "rising-tide")?;
    let leaf = rt_dir.join(leaf_subdir);
    check_optional_regular_dir(&leaf, leaf_subdir)?;
    Ok(leaf)
}

fn check_optional_regular_dir(dir: &std::path::Path, label: &str) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!(
                    "{label} directory `{}` must be a regular directory, not a symlink or file",
                    dir.display()
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

fn load_receipts(
    dir: &std::path::Path,
) -> molten::failures::Result<(Vec<molten::rising_tide::RisingTideReceipt>, Vec<molten::rising_tide::RejectedReceipt>)>
{
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!("receipts directory `{}` must be a regular directory", dir.display())));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = list_json_files(dir)?;
    paths.sort();

    let mut receipts = Vec::new();
    let mut tampered = Vec::new();
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid(format!("non-UTF-8 receipt filename: {}", path.display())))?;
        let receipt: molten::rising_tide::RisingTideReceipt = read_bounded_json(&path)?;
        let actual_blake3 = receipt.receipt_blake3();
        if actual_blake3 != stem {
            tampered.push(molten::rising_tide::RejectedReceipt {
                receipt_blake3: actual_blake3.clone(),
                repo: receipt.repo,
                host: receipt.host,
                provenance_class: receipt.provenance_class,
                reason: molten::rising_tide::ReceiptRejectionReason::TamperedContentHash,
                detail: format!("receipt file `{}.json` content hash `{actual_blake3}` does not match filename", stem),
            });
            continue;
        }
        receipts.push(receipt);
    }
    Ok((receipts, tampered))
}

fn load_schedules(dir: &std::path::Path) -> molten::failures::Result<Vec<molten::rising_tide::RisingTideSchedule>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!("schedules directory `{}` must be a regular directory", dir.display())));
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
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid(format!("non-UTF-8 schedule filename: {}", path.display())))?;
        let schedule: molten::rising_tide::RisingTideSchedule = read_bounded_json(&path)?;
        if schedule.schedule_id != stem {
            return Err(invalid(format!(
                "schedule file `{stem}.json` schedule_id `{}` does not match filename stem",
                schedule.schedule_id
            )));
        }
        if !seen_ids.insert(schedule.schedule_id.clone()) {
            return Err(invalid(format!("duplicate schedule_id `{}` in schedules directory", schedule.schedule_id)));
        }
        schedules.push(schedule);
    }
    Ok(schedules)
}

fn list_json_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(molten::failures::Failure::from)? {
        let entry = entry.map_err(molten::failures::Failure::from)?;
        let file_type = entry.file_type().map_err(molten::failures::Failure::from)?;
        if file_type.is_symlink() {
            return Err(invalid(format!("unexpected symlink in {}: {}", dir.display(), entry.path().display())));
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(invalid(format!("non-UTF-8 file name in {}", dir.display())));
        };
        if name.starts_with('.') || !name.ends_with(".json") {
            continue;
        }
        if !file_type.is_file() {
            return Err(invalid(format!("expected regular file for JSON artifact {}", entry.path().display())));
        }
        out.push(entry.path());
    }
    Ok(out)
}

fn open_regular_nofollow_readonly(path: &std::path::Path, label: &str) -> molten::failures::Result<std::fs::File> {
    let owned_fd = rustix::fs::open(
        path,
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK,
        rustix::fs::Mode::empty(),
    )
    .map_err(|error| invalid(format!("open {label} {}: {error}", path.display())))?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(invalid(format!("{label} `{}` must be a regular file", path.display())));
    }
    Ok(file)
}

fn read_existing_signing_key(path: &std::path::Path) -> molten::failures::Result<ed25519_dalek::SigningKey> {
    let file = open_regular_nofollow_readonly(path, "signing_key")?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_SIGNING_KEY_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > MAX_SIGNING_KEY_BYTES {
        return Err(invalid("signing key file exceeds maximum expected size"));
    }
    let seed = molten::daemon_core::parse_ed25519_seed(&bytes)?;
    Ok(ed25519_dalek::SigningKey::from_bytes(&seed))
}

fn load_or_create_signing_key(path: &std::path::Path) -> molten::failures::Result<ed25519_dalek::SigningKey> {
    validate_no_traversal_or_symlink_path(path, "signing_key")?;
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid(format!("signing key `{}` must be a regular file, not a symlink", path.display())));
            }
            return read_existing_signing_key(path);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
        validate_no_traversal_or_symlink_path(parent, "signing_key parent")?;
    }

    let seed = molten::daemon_core::generate_ed25519_seed()?;
    match rustix::fs::open(
        path,
        rustix::fs::OFlags::WRONLY
            | rustix::fs::OFlags::CREATE
            | rustix::fs::OFlags::EXCL
            | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    ) {
        Ok(owned_fd) => {
            let mut file = std::fs::File::from(owned_fd);
            std::io::Write::write_all(&mut file, &seed).map_err(molten::failures::Failure::from)?;
            file.sync_all().map_err(molten::failures::Failure::from)?;
            Ok(ed25519_dalek::SigningKey::from_bytes(&seed))
        }
        Err(rustix::io::Errno::EXIST) => read_existing_signing_key(path),
        Err(error) => Err(invalid(format!("create signing key {}: {error}", path.display()))),
    }
}

fn acquire_schedule_lock(sched_dir: &std::path::Path) -> molten::failures::Result<std::fs::File> {
    let lock_path = sched_dir.join(CLAIM_LOCK_FILE);
    let owned_fd = rustix::fs::open(
        &lock_path,
        rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .map_err(|error| invalid(format!("open schedule lock {}: {error}", lock_path.display())))?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(invalid(format!("schedule lock `{}` must be a regular file", lock_path.display())));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)
        .map_err(|error| invalid(format!("acquire schedule lock {}: {error}", lock_path.display())))?;
    Ok(file)
}

fn read_bounded_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> molten::failures::Result<T> {
    let file = open_regular_nofollow_readonly(path, "JSON artifact")?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_JSON_FILE_BYTES + 1), &mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > MAX_JSON_FILE_BYTES {
        return Err(invalid(format!("JSON file {} exceeds {MAX_JSON_FILE_BYTES} byte bound", path.display())));
    }
    serde_json::from_slice(&bytes).map_err(|error| invalid(format!("parse JSON {}: {error}", path.display())))
}

fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> molten::failures::Result<()> {
    let Some(name) = path.file_name() else {
        return Err(invalid(format!("output path {} has no file name", path.display())));
    };
    validate_no_traversal_or_symlink_path(path, "output")?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
        validate_no_traversal_or_symlink_path(parent, "output parent")?;
    }
    let nonce = molten::daemon_core::random_staging_nonce()?;
    let mut staging_name = std::ffi::OsString::from(".");
    staging_name.push(name);
    staging_name.push(format!(".staging.{}", hex::encode(nonce)));
    let staging = path.with_file_name(staging_name);

    let write_result = (|| -> molten::failures::Result<()> {
        let owned_fd = rustix::fs::open(
            &staging,
            rustix::fs::OFlags::WRONLY
                | rustix::fs::OFlags::CREATE
                | rustix::fs::OFlags::EXCL
                | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        )
        .map_err(|error| invalid(format!("create staging file {}: {error}", staging.display())))?;
        let mut file = std::fs::File::from(owned_fd);
        std::io::Write::write_all(&mut file, bytes).map_err(molten::failures::Failure::from)?;
        file.sync_all().map_err(molten::failures::Failure::from)?;
        drop(file);
        std::fs::rename(&staging, path).map_err(molten::failures::Failure::from)
    })();
    if write_result.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    write_result
}

fn validate_schedule_id_filename(schedule_id: &str) -> molten::failures::Result<()> {
    if schedule_id.is_empty()
        || schedule_id == "."
        || schedule_id == ".."
        || schedule_id.starts_with('.')
        || schedule_id.contains("..")
        || !schedule_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(invalid(format!(
            "invalid schedule_id `{schedule_id}`: must contain only [A-Za-z0-9._-] without leading dot or path traversal"
        )));
    }
    Ok(())
}

fn parse_kv_pairs(
    raw_items: &[String],
    flag_name: &str,
) -> molten::failures::Result<std::collections::BTreeMap<String, String>> {
    let mut map = std::collections::BTreeMap::new();
    for item in raw_items {
        let Some((key, value)) = item.split_once('=') else {
            return Err(invalid(format!("invalid --{flag_name} `{item}`: expected KEY=VALUE")));
        };
        if key.trim().is_empty() || value.trim().is_empty() {
            return Err(invalid(format!("invalid --{flag_name} `{item}`: key and value must not be empty")));
        }
        map.insert(key.to_owned(), value.to_owned());
    }
    Ok(map)
}

fn resolve_trusted_pubkeys(raw_keys: &[String]) -> molten::failures::Result<Vec<ed25519_dalek::VerifyingKey>> {
    let hex_keys: Vec<String> = if raw_keys.is_empty() {
        molten::daemon_core::load_operator_trusted_ed25519_public_keys().map_err(|error| {
            invalid(format!(
                "rising-tide requires --trusted-pubkey, {}, or {}: {error}",
                molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_ENV,
                molten::daemon_core::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE,
            ))
        })?
    } else {
        raw_keys.to_vec()
    };
    if hex_keys.is_empty() {
        return Err(invalid("rising-tide trusted pubkeys allowlist must be non-empty"));
    }
    let mut keys = Vec::with_capacity(hex_keys.len());
    for raw in &hex_keys {
        let key = molten::rising_tide::parse_verifying_key_id(raw)
            .map_err(|error| invalid(format!("invalid trusted pubkey `{raw}`: {error}")))?;
        keys.push(key);
    }
    Ok(keys)
}

fn current_unix_secs() -> molten::failures::Result<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| invalid(format!("system clock before UNIX_EPOCH: {error}")))
}

fn invalid(message: impl Into<String>) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}

#[cfg(test)]
mod tests {
    #[derive(clap::Parser)]
    struct Harness {
        #[command(subcommand)]
        command: super::RisingTideCommand,
    }

    fn gen_hex(label: &str) -> String {
        blake3::hash(label.as_bytes()).to_hex().to_string()
    }

    #[test]
    fn clap_parses_all_rising_tide_subcommands_and_end_to_end_flows() {
        let workspace = crate::test_support::process_workspace("cli-rising-tide").expect("isolated workspace");
        let state_root = workspace.join("state");
        let state_root_str = state_root.to_str().expect("utf8 state root");
        let candidate_gen = gen_hex("world-gen-v1");

        // 1. Emit DeterministicChaosControlVm receipt.
        let parsed_emit_vm = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "emit",
            "--state-root",
            state_root_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "britton-desktop",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            &candidate_gen,
            "--provenance",
            "deterministic_chaos_control_vm",
            "--status",
            "verified",
            "--non-claim",
            "does not claim macOS Darwin guest execution",
            "--profile",
            "chaos-vm-tier1",
            "--ttl-secs",
            "3600",
            "--logical-tick",
            "10",
            "--recorded-at-unix",
            "1000",
            "--json",
        ])
        .expect("clap parses emit");
        super::run_rising_tide_command(parsed_emit_vm.command).expect("emit vm receipt");

        // Confirm default signing key was generated in <state-root>/source-trust-signing.key.
        let key_path = state_root.join(super::DEFAULT_SIGNING_KEY_FILE);
        let seed = std::fs::read(&key_path).expect("generated key exists");
        assert_eq!(seed.len(), 32);
        let seed_arr: [u8; 32] = seed.try_into().expect("32-byte seed");
        let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed_arr);
        let trusted_pubkey = molten::rising_tide::verifying_key_id(&signing_key.verifying_key());

        // 2. Emit FreshPhysicalHost receipt.
        let parsed_emit_phys = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "emit",
            "--state-root",
            state_root_str,
            "--repo",
            "Aspen",
            "--git-rev",
            "ba34236e6",
            "--host",
            "aspen1",
            "--arch",
            "x86_64-linux",
            "--generation-blake3",
            &candidate_gen,
            "--provenance",
            "fresh_physical_host",
            "--status",
            "verified",
            "--non-claim",
            "does not claim cross-host network partition recovery",
            "--ttl-secs",
            "3600",
            "--logical-tick",
            "11",
            "--recorded-at-unix",
            "1005",
            "--json",
        ])
        .expect("clap parses emit phys");
        super::run_rising_tide_command(parsed_emit_phys.command).expect("emit physical receipt");

        // 3. Schedule set & schedule-due (non-KVM skips KVM; KVM claims and bumps fence).
        let parsed_sched_set = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "schedule-set",
            "--state-root",
            state_root_str,
            "--schedule-id",
            "kvm-tier1",
            "--profile",
            "chaos-vm-tier1",
            "--interval-secs",
            "3600",
            "--require-verify-kvm",
            "--require-arch",
            "x86_64-linux",
            "--next-due-unix",
            "1000",
            "--json",
        ])
        .expect("clap parses schedule-set");
        super::run_rising_tide_command(parsed_sched_set.command).expect("schedule-set");

        let parsed_due_non_kvm = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "schedule-due",
            "--state-root",
            state_root_str,
            "--host",
            "britton-mac-pro",
            "--arch",
            "aarch64-darwin",
            "--now-unix",
            "1200",
            "--claim",
            "--json",
        ])
        .expect("clap parses schedule-due non-kvm");
        super::run_rising_tide_command(parsed_due_non_kvm.command).expect("non-kvm schedule-due");
        let after_non_kvm: molten::rising_tide::RisingTideSchedule =
            super::read_bounded_json(&super::schedules_dir(&state_root).join("kvm-tier1.json")).expect("read schedule");
        assert_eq!(after_non_kvm.generation_fence, 1, "non-KVM host must not claim KVM schedule");

        let parsed_due_kvm = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "schedule-due",
            "--state-root",
            state_root_str,
            "--host",
            "britton-desktop",
            "--arch",
            "x86_64-linux",
            "--verify-kvm",
            "--dev-kvm-present",
            "--now-unix",
            "1200",
            "--claim",
            "--json",
        ])
        .expect("clap parses schedule-due kvm");
        super::run_rising_tide_command(parsed_due_kvm.command).expect("kvm schedule-due claim");
        let after_kvm: molten::rising_tide::RisingTideSchedule =
            super::read_bounded_json(&super::schedules_dir(&state_root).join("kvm-tier1.json"))
                .expect("read claimed schedule");
        assert_eq!(after_kvm.generation_fence, 2);
        assert_eq!(after_kvm.next_due_unix_secs, 4800);
        assert_eq!(after_kvm.last_claimed_by.as_deref(), Some("britton-desktop"));

        // 4. Matrix succeeds and verifies signatures against pinned trusted pubkey.
        let parsed_matrix = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "matrix",
            "--state-root",
            state_root_str,
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            &trusted_pubkey,
            "--now-unix",
            "1200",
            "--json",
        ])
        .expect("clap parses matrix");
        super::run_rising_tide_command(parsed_matrix.command).expect("matrix succeeds");

        // 5. Promote-check allows when all required classes are verified & fresh.
        let parsed_promote_allow = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "promote-check",
            "--state-root",
            state_root_str,
            "--candidate-gen",
            &candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--require",
            "fresh_physical_host",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            &trusted_pubkey,
            "--now-unix",
            "1200",
            "--json",
        ])
        .expect("clap parses promote-check allow");
        super::run_rising_tide_command(parsed_promote_allow.command).expect("promote-check allows");

        // 6. Promote-check denies when CrossHostLive is also required but missing.
        let parsed_promote_deny = <Harness as clap::Parser>::try_parse_from([
            "rising-tide",
            "promote-check",
            "--state-root",
            state_root_str,
            "--candidate-gen",
            &candidate_gen,
            "--require",
            "deterministic_chaos_control_vm",
            "--require",
            "cross_host_live",
            "--expected-rev",
            "Aspen=ba34236e6",
            "--trusted-pubkey",
            &trusted_pubkey,
            "--now-unix",
            "1200",
            "--json",
        ])
        .expect("clap parses promote-check deny");
        super::run_rising_tide_command(parsed_promote_deny.command)
            .expect_err("promote-check denies missing CrossHostLive");
    }
}
