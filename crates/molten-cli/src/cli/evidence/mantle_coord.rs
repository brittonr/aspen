//! `molten mantle-coord`: Aspen-owned Mantle GC lease pinning, fail-closed GC plan safety checks
//! with generation-fenced receipt claims, and fleet-wide Flake-Replay / Debug-Snapshot indexing.

const MANTLE_COORD_DIR: &str = "mantle-coord";
const LEASES_SUBDIR: &str = "leases";
const GC_FENCES_SUBDIR: &str = "gc-fences";
const GC_RECEIPTS_SUBDIR: &str = "gc-receipts";
const REPLAYS_SUBDIR: &str = "replays";
const COORD_LOCK_FILE: &str = ".coord.lock";
const HOST_GC_FENCE_SCHEMA: &str = "aspen.mantle.gc-host-fence.v1";
const DEFAULT_STORE_DIR: &str = "/nix/store";
const MAX_JSON_FILE_BYTES: u64 = 1_048_576;
const MAX_DIR_ENTRIES: usize = 65_536;
const DEFAULT_REPLAY_NON_CLAIM: &str =
    "index entry records bundle digest and iroh blob ticket only; remote blob availability is not verified";

#[derive(Debug, clap::Args)]
pub(crate) struct LeasePinArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) lease_id: String,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long = "path", required = true)]
    pub(crate) paths: Vec<String>,
    #[arg(long)]
    pub(crate) now_ms: u64,
    #[arg(long)]
    pub(crate) ttl_ms: u64,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct GcPlanCheckArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) plan_digest: String,
    #[arg(long = "evict")]
    pub(crate) evict_paths: Vec<String>,
    #[arg(long)]
    pub(crate) now_ms: u64,
    #[arg(long, default_value = DEFAULT_STORE_DIR)]
    pub(crate) store_dir: String,
    #[arg(long = "protected")]
    pub(crate) protected_paths: Vec<String>,
    #[arg(long = "candidate-root")]
    pub(crate) candidate_roots: Vec<String>,
    #[arg(long)]
    pub(crate) override_reason: Option<String>,
    #[arg(long = "non-claim")]
    pub(crate) non_claims: Vec<String>,
    #[arg(long)]
    pub(crate) claim: bool,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ReplayRecordArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) replay_id: String,
    #[arg(long)]
    pub(crate) schema: String,
    #[arg(long)]
    pub(crate) host: String,
    #[arg(long)]
    pub(crate) repo: String,
    #[arg(long)]
    pub(crate) rev: String,
    #[arg(long)]
    pub(crate) target: String,
    #[arg(long)]
    pub(crate) bundle_blake3: String,
    #[arg(long)]
    pub(crate) ticket: String,
    #[arg(long)]
    pub(crate) now_ms: u64,
    #[arg(long = "non-claim")]
    pub(crate) non_claims: Vec<String>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ReplayListArgs {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) repo: Option<String>,
    #[arg(long)]
    pub(crate) host: Option<String>,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum MantleCoordCommand {
    LeasePin(LeasePinArgs),
    GcPlanCheck(GcPlanCheckArgs),
    ReplayRecord(ReplayRecordArgs),
    ReplayList(ReplayListArgs),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HostGcFenceState {
    schema: String,
    host: String,
    generation_fence: u64,
    last_plan_digest_blake3: String,
    last_decision_digest_blake3: String,
    updated_at_ms: u64,
}

#[derive(Debug, serde::Serialize)]
struct LeasePinOutput {
    path: String,
    lease: molten::mantle_coord::MantleGcLease,
}

#[derive(Debug, serde::Serialize)]
struct GcPlanCheckOutput {
    claimed: bool,
    fence_path: Option<String>,
    receipt_path: Option<String>,
    result: molten::mantle_coord::GcSafetyDecision,
}

#[derive(Debug, serde::Serialize)]
struct ReplayRecordOutput {
    path: String,
    record_digest_blake3: String,
    record: molten::mantle_coord::FlakeReplayRecord,
}

#[derive(Debug, serde::Serialize)]
struct ReplayListOutput {
    schema: String,
    count: usize,
    index_digest_blake3: String,
    records: Vec<molten::mantle_coord::FlakeReplayRecord>,
}

pub(crate) fn run_mantle_coord_command(command: MantleCoordCommand) -> molten::failures::Result<()> {
    match command {
        MantleCoordCommand::LeasePin(args) => run_lease_pin(args),
        MantleCoordCommand::GcPlanCheck(args) => run_gc_plan_check(args),
        MantleCoordCommand::ReplayRecord(args) => run_replay_record(args),
        MantleCoordCommand::ReplayList(args) => run_replay_list(args),
    }
}

fn run_lease_pin(args: LeasePinArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.lease_id, "lease_id")
        .map_err(|error| invalid(format!("{error}")))?;
    molten::mantle_coord::validate_safe_stem(&args.host, "host").map_err(|error| invalid(format!("{error}")))?;
    if args.ttl_ms == 0 {
        return Err(invalid("ttl_ms must be greater than zero"));
    }
    let expires_at_ms = args.now_ms.checked_add(args.ttl_ms).ok_or_else(|| invalid("now_ms + ttl_ms overflow"))?;

    let lease = molten::mantle_coord::MantleGcLease {
        schema: String::from(molten::mantle_coord::MANTLE_GC_LEASE_SCHEMA),
        lease_id: args.lease_id,
        host: args.host,
        pinned_store_paths: args.paths,
        created_at_ms: args.now_ms,
        expires_at_ms,
    };
    lease.validate().map_err(|error| invalid(format!("invalid GC lease: {error}")))?;

    let leases_dir = validate_state_subdir(&args.state_root, LEASES_SUBDIR)?;
    std::fs::create_dir_all(&leases_dir).map_err(molten::failures::Failure::from)?;
    validate_state_subdir(&args.state_root, LEASES_SUBDIR)?;
    let _lock = acquire_state_lock(&args.state_root)?;

    let lease_path = leases_dir.join(format!("{}.json", lease.lease_id));
    check_optional_regular_file(&lease_path, "lease")?;

    let mut rendered_file =
        serde_json::to_string_pretty(&lease).map_err(|error| invalid(format!("serialize lease: {error}")))?;
    rendered_file.push('\n');
    write_atomic(&lease_path, rendered_file.as_bytes())?;

    if args.json {
        let output = LeasePinOutput {
            path: lease_path.display().to_string(),
            lease,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| invalid(format!("serialize lease-pin output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "mantle-coord lease-pin lease_id={} host={} paths={} expires_at_ms={} path={}",
            lease.lease_id,
            lease.host,
            lease.pinned_store_paths.len(),
            lease.expires_at_ms,
            lease_path.display()
        );
    }
    Ok(())
}

fn run_gc_plan_check(args: GcPlanCheckArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.host, "host").map_err(|error| invalid(format!("{error}")))?;
    let leases_dir = validate_state_subdir(&args.state_root, LEASES_SUBDIR)?;
    let fences_dir = validate_state_subdir(&args.state_root, GC_FENCES_SUBDIR)?;
    let receipts_dir = validate_state_subdir(&args.state_root, GC_RECEIPTS_SUBDIR)?;

    let _lock = if args.claim {
        let coord_dir = args.state_root.join(MANTLE_COORD_DIR);
        std::fs::create_dir_all(&coord_dir).map_err(molten::failures::Failure::from)?;
        validate_state_subdir(&args.state_root, LEASES_SUBDIR)?;
        validate_state_subdir(&args.state_root, GC_FENCES_SUBDIR)?;
        validate_state_subdir(&args.state_root, GC_RECEIPTS_SUBDIR)?;
        Some(acquire_state_lock(&args.state_root)?)
    } else {
        None
    };

    let leases = load_leases(&leases_dir)?;
    let current_fence = load_host_fence(&fences_dir, &args.host)?;

    let mut protected_paths: Vec<String> =
        molten::mantle_coord::DEFAULT_PROTECTED_TCB_PATHS.iter().map(|path| String::from(*path)).collect();
    protected_paths.extend(args.protected_paths);

    let plan_digest_blake3 = strip_optional_b3_prefix(&args.plan_digest);
    let plan = molten::mantle_coord::MantleGcPlan {
        host: args.host.clone(),
        store_dir: args.store_dir,
        plan_digest_blake3,
        evict_paths: args.evict_paths,
        generation_fence: current_fence,
        fabric_time_ms: args.now_ms,
        override_reason: args.override_reason,
        non_claims: args.non_claims,
    };

    let decision =
        molten::mantle_coord::evaluate_gc_plan_safety(&plan, &leases, &args.candidate_roots, &protected_paths);

    let (claimed, fence_path, receipt_path) = if args.claim && decision.is_allowed() {
        let claim_ctx = GcClaimWriteContext {
            state_root: &args.state_root,
            fences_dir: &fences_dir,
            receipts_dir: &receipts_dir,
            host: &args.host,
            now_ms: args.now_ms,
        };
        persist_gc_claim(&claim_ctx, &decision)?
    } else {
        (false, None, None)
    };

    let output = GcPlanCheckOutput {
        claimed,
        fence_path,
        receipt_path,
        result: decision,
    };
    print_gc_decision(&output, args.json)?;

    match &output.result {
        molten::mantle_coord::GcSafetyDecision::Allow { .. } => Ok(()),
        molten::mantle_coord::GcSafetyDecision::Deny { host, reason, .. } => {
            Err(invalid(format!("mantle GC plan denied for host `{host}`: {reason}")))
        }
    }
}

struct GcClaimWriteContext<'a> {
    state_root: &'a std::path::Path,
    fences_dir: &'a std::path::Path,
    receipts_dir: &'a std::path::Path,
    host: &'a str,
    now_ms: u64,
}

fn persist_gc_claim(
    ctx: &GcClaimWriteContext<'_>,
    decision: &molten::mantle_coord::GcSafetyDecision,
) -> molten::failures::Result<(bool, Option<String>, Option<String>)> {
    let molten::mantle_coord::GcSafetyDecision::Allow {
        generation_fence,
        decision_digest_blake3,
        plan_digest_blake3,
        ..
    } = decision
    else {
        return Ok((false, None, None));
    };

    std::fs::create_dir_all(ctx.receipts_dir).map_err(molten::failures::Failure::from)?;
    std::fs::create_dir_all(ctx.fences_dir).map_err(molten::failures::Failure::from)?;
    validate_state_subdir(ctx.state_root, GC_RECEIPTS_SUBDIR)?;
    validate_state_subdir(ctx.state_root, GC_FENCES_SUBDIR)?;

    // Validate both target paths and persist the immutable GC decision receipt BEFORE bumping the
    // host fence so a bad or symlinked receipt target can never advance `generation_fence`.
    let decision_receipt_path = ctx.receipts_dir.join(format!("{decision_digest_blake3}.json"));
    let host_fence_path = ctx.fences_dir.join(format!("{}.json", ctx.host));
    check_optional_regular_file(&decision_receipt_path, "GC decision receipt")?;
    check_optional_regular_file(&host_fence_path, "host GC fence")?;

    let mut rendered_receipt = serde_json::to_string_pretty(decision)
        .map_err(|error| invalid(format!("serialize GC decision receipt: {error}")))?;
    rendered_receipt.push('\n');
    write_atomic(&decision_receipt_path, rendered_receipt.as_bytes())?;

    let fence_state = HostGcFenceState {
        schema: String::from(HOST_GC_FENCE_SCHEMA),
        host: ctx.host.to_owned(),
        generation_fence: *generation_fence,
        last_plan_digest_blake3: plan_digest_blake3.clone(),
        last_decision_digest_blake3: decision_digest_blake3.clone(),
        updated_at_ms: ctx.now_ms,
    };
    let mut rendered_fence = serde_json::to_string_pretty(&fence_state)
        .map_err(|error| invalid(format!("serialize host GC fence: {error}")))?;
    rendered_fence.push('\n');
    write_atomic(&host_fence_path, rendered_fence.as_bytes())?;

    Ok((true, Some(host_fence_path.display().to_string()), Some(decision_receipt_path.display().to_string())))
}

fn print_gc_decision(output: &GcPlanCheckOutput, as_json: bool) -> molten::failures::Result<()> {
    if as_json {
        let rendered = serde_json::to_string_pretty(output)
            .map_err(|error| invalid(format!("serialize gc-plan-check output: {error}")))?;
        println!("{rendered}");
        return Ok(());
    }
    match &output.result {
        molten::mantle_coord::GcSafetyDecision::Allow {
            host,
            generation_fence,
            decision_digest_blake3,
            ..
        } => println!(
            "mantle-coord gc-plan-check allow host={host} fence={generation_fence} claimed={} digest={decision_digest_blake3}",
            output.claimed
        ),
        molten::mantle_coord::GcSafetyDecision::Deny {
            host,
            conflicting_paths,
            reason,
            ..
        } => println!(
            "mantle-coord gc-plan-check deny host={host} conflicts={} reason={reason}",
            conflicting_paths.len()
        ),
    }
    Ok(())
}

fn run_replay_record(args: ReplayRecordArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.replay_id, "replay_id")
        .map_err(|error| invalid(format!("{error}")))?;

    let non_claims = if args.non_claims.is_empty() {
        vec![String::from(DEFAULT_REPLAY_NON_CLAIM)]
    } else {
        args.non_claims
    };

    let record = molten::mantle_coord::FlakeReplayRecord {
        replay_id: args.replay_id,
        schema: args.schema,
        host: args.host,
        repo: args.repo,
        rev: args.rev,
        target: args.target,
        bundle_blake3: strip_optional_b3_prefix(&args.bundle_blake3),
        iroh_blob_ticket: args.ticket,
        fabric_time_ms: args.now_ms,
        non_claims,
    };
    record.validate().map_err(|error| invalid(format!("invalid flake-replay record: {error}")))?;

    let replays_dir = validate_state_subdir(&args.state_root, REPLAYS_SUBDIR)?;
    std::fs::create_dir_all(&replays_dir).map_err(molten::failures::Failure::from)?;
    validate_state_subdir(&args.state_root, REPLAYS_SUBDIR)?;
    let _lock = acquire_state_lock(&args.state_root)?;

    let record_path = replays_dir.join(format!("{}.json", record.replay_id));
    write_replay_if_absent_or_identical(&record_path, &record)?;

    let record_digest_blake3 = record.record_digest_blake3();
    if args.json {
        let output = ReplayRecordOutput {
            path: record_path.display().to_string(),
            record_digest_blake3,
            record,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| invalid(format!("serialize replay-record output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "mantle-coord replay-record replay_id={} schema={} host={} repo={} digest={record_digest_blake3} path={}",
            record.replay_id,
            record.schema,
            record.host,
            record.repo,
            record_path.display()
        );
    }
    Ok(())
}

fn write_replay_if_absent_or_identical(
    record_path: &std::path::Path,
    record: &molten::mantle_coord::FlakeReplayRecord,
) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(record_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid(format!(
                    "replay record path `{}` must be a regular file, not a symlink",
                    record_path.display()
                )));
            }
            let existing: molten::mantle_coord::FlakeReplayRecord = read_bounded_json(record_path)?;
            if existing != *record {
                return Err(invalid(format!(
                    "conflicting replay record already exists for replay_id `{}`",
                    record.replay_id
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut rendered_file = serde_json::to_string_pretty(record)
                .map_err(|error| invalid(format!("serialize replay record: {error}")))?;
            rendered_file.push('\n');
            write_atomic(record_path, rendered_file.as_bytes())
        }
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

fn run_replay_list(args: ReplayListArgs) -> molten::failures::Result<()> {
    validate_clean_state_root(&args.state_root)?;
    let replays_dir = validate_state_subdir(&args.state_root, REPLAYS_SUBDIR)?;
    let loaded = load_replays(&replays_dir)?;
    let index = molten::mantle_coord::FlakeReplayIndex::from_records(loaded)
        .map_err(|error| invalid(format!("build flake-replay index: {error}")))?;
    let filtered: Vec<molten::mantle_coord::FlakeReplayRecord> =
        index.filter(args.repo.as_deref(), args.host.as_deref()).into_iter().cloned().collect();
    let index_digest_blake3 = index.index_digest_blake3();

    if args.json {
        let output = ReplayListOutput {
            schema: index.schema,
            count: filtered.len(),
            index_digest_blake3,
            records: filtered,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| invalid(format!("serialize replay-list output: {error}")))?;
        println!("{rendered}");
    } else {
        println!("mantle-coord replay-list count={} index_digest={index_digest_blake3}", filtered.len());
        for item in &filtered {
            println!(
                "  {} schema={} host={} repo={} rev={} target={} bundle={} ticket={}",
                item.replay_id,
                item.schema,
                item.host,
                item.repo,
                item.rev,
                item.target,
                item.bundle_blake3,
                item.iroh_blob_ticket
            );
        }
    }
    Ok(())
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

fn validate_state_subdir(
    state_root: &std::path::Path,
    leaf_subdir: &str,
) -> molten::failures::Result<std::path::PathBuf> {
    let coord_dir = state_root.join(MANTLE_COORD_DIR);
    check_optional_regular_dir(&coord_dir, MANTLE_COORD_DIR)?;
    let leaf = coord_dir.join(leaf_subdir);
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

fn check_optional_regular_file(path: &std::path::Path, label: &str) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid(format!(
                    "{label} path `{}` must be a regular file, not a symlink or directory",
                    path.display()
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

fn acquire_state_lock(state_root: &std::path::Path) -> molten::failures::Result<std::fs::File> {
    let coord_dir = state_root.join(MANTLE_COORD_DIR);
    check_optional_regular_dir(&coord_dir, MANTLE_COORD_DIR)?;
    let lock_path = coord_dir.join(COORD_LOCK_FILE);
    let owned_fd = rustix::fs::open(
        &lock_path,
        rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .map_err(|error| invalid(format!("open mantle-coord lock {}: {error}", lock_path.display())))?;
    let file = std::fs::File::from(owned_fd);
    let meta = file.metadata().map_err(molten::failures::Failure::from)?;
    if !meta.is_file() {
        return Err(invalid(format!("mantle-coord lock `{}` must be a regular file", lock_path.display())));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)
        .map_err(|error| invalid(format!("acquire mantle-coord lock {}: {error}", lock_path.display())))?;
    Ok(file)
}

fn load_leases(dir: &std::path::Path) -> molten::failures::Result<Vec<molten::mantle_coord::MantleGcLease>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!("leases directory `{}` must be a regular directory", dir.display())));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = list_json_files(dir)?;
    paths.sort();
    let mut leases = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid(format!("non-UTF-8 lease filename: {}", path.display())))?;
        let lease: molten::mantle_coord::MantleGcLease = read_bounded_json(&path)?;
        if lease.lease_id != stem {
            return Err(invalid(format!(
                "lease file `{stem}.json` lease_id `{}` does not match filename stem",
                lease.lease_id
            )));
        }
        lease.validate().map_err(|error| invalid(format!("invalid lease file `{stem}.json`: {error}")))?;
        if !seen_ids.insert(lease.lease_id.clone()) {
            return Err(invalid(format!("duplicate lease_id `{}` in leases directory", lease.lease_id)));
        }
        leases.push(lease);
    }
    Ok(leases)
}

fn load_host_fence(fences_dir: &std::path::Path, host: &str) -> molten::failures::Result<u64> {
    let fence_path = fences_dir.join(format!("{host}.json"));
    match std::fs::symlink_metadata(&fence_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid(format!(
                    "host GC fence `{}` must be a regular file, not a symlink",
                    fence_path.display()
                )));
            }
            let state: HostGcFenceState = read_bounded_json(&fence_path)?;
            if state.schema != HOST_GC_FENCE_SCHEMA {
                return Err(invalid(format!(
                    "host GC fence `{}` has invalid schema `{}`",
                    fence_path.display(),
                    state.schema
                )));
            }
            if state.host != host {
                return Err(invalid(format!(
                    "host GC fence `{host}.json` host `{}` does not match filename stem",
                    state.host
                )));
            }
            if state.generation_fence == 0 {
                return Err(invalid(format!(
                    "host GC fence `{}` must have non-zero generation_fence",
                    fence_path.display()
                )));
            }
            molten::mantle_coord::validate_blake3_hex(&state.last_plan_digest_blake3, "last_plan_digest_blake3")
                .map_err(|error| invalid(format!("host GC fence `{}` invalid: {error}", fence_path.display())))?;
            molten::mantle_coord::validate_blake3_hex(
                &state.last_decision_digest_blake3,
                "last_decision_digest_blake3",
            )
            .map_err(|error| invalid(format!("host GC fence `{}` invalid: {error}", fence_path.display())))?;
            Ok(state.generation_fence)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

fn load_replays(dir: &std::path::Path) -> molten::failures::Result<Vec<molten::mantle_coord::FlakeReplayRecord>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid(format!("replays directory `{}` must be a regular directory", dir.display())));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = list_json_files(dir)?;
    paths.sort();
    let mut records = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid(format!("non-UTF-8 replay filename: {}", path.display())))?;
        let record: molten::mantle_coord::FlakeReplayRecord = read_bounded_json(&path)?;
        if record.replay_id != stem {
            return Err(invalid(format!(
                "replay file `{stem}.json` replay_id `{}` does not match filename stem",
                record.replay_id
            )));
        }
        record.validate().map_err(|error| invalid(format!("invalid replay file `{stem}.json`: {error}")))?;
        if !seen_ids.insert(record.replay_id.clone()) {
            return Err(invalid(format!("duplicate replay_id `{}` in replays directory", record.replay_id)));
        }
        records.push(record);
    }
    Ok(records)
}

fn list_json_files(dir: &std::path::Path) -> molten::failures::Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::new();
    let mut visited: usize = 0;
    for entry in std::fs::read_dir(dir).map_err(molten::failures::Failure::from)? {
        visited += 1;
        if visited > MAX_DIR_ENTRIES {
            return Err(invalid(format!("directory {} exceeds {MAX_DIR_ENTRIES} entry bound", dir.display())));
        }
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

fn strip_optional_b3_prefix(raw: &str) -> String {
    raw.strip_prefix("b3:").unwrap_or(raw).to_owned()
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

fn invalid(message: impl Into<String>) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}

#[cfg(test)]
mod tests {
    #[derive(clap::Parser)]
    struct Harness {
        #[command(subcommand)]
        command: super::MantleCoordCommand,
    }

    fn plan_hex(label: &str) -> String {
        blake3::hash(label.as_bytes()).to_hex().to_string()
    }

    #[test]
    fn clap_parses_all_mantle_coord_subcommands_and_roundtrips() {
        let workspace = crate::test_support::process_workspace("cli-mantle-coord").expect("isolated workspace");
        let state_root = workspace.join("state");
        let state_root_str = state_root.to_str().expect("utf8 state root");
        let digest = plan_hex("gc-plan-unit");

        // 1. Pin an active fleet build lease.
        let pin = <Harness as clap::Parser>::try_parse_from([
            "mantle-coord",
            "lease-pin",
            "--state-root",
            state_root_str,
            "--lease-id",
            "build-lease-1",
            "--host",
            "aspen1",
            "--path",
            "/nix/store/aaa-active-build",
            "--now-ms",
            "1000",
            "--ttl-ms",
            "5000",
            "--json",
        ])
        .expect("parse lease-pin");
        super::run_mantle_coord_command(pin.command).expect("lease-pin succeeds");

        // 2. Active lease blocks gc-plan-check.
        let blocked = <Harness as clap::Parser>::try_parse_from([
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_root_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            &digest,
            "--evict",
            "/nix/store/aaa-active-build",
            "--now-ms",
            "2000",
            "--claim",
            "--json",
        ])
        .expect("parse gc-plan-check blocked");
        super::run_mantle_coord_command(blocked.command).expect_err("active lease must block GC");

        // 3. Expired lease allows gc-plan-check --claim and increments fence.
        let allowed = <Harness as clap::Parser>::try_parse_from([
            "mantle-coord",
            "gc-plan-check",
            "--state-root",
            state_root_str,
            "--host",
            "britton-desktop",
            "--plan-digest",
            &digest,
            "--evict",
            "/nix/store/aaa-active-build",
            "--now-ms",
            "6000",
            "--claim",
            "--json",
        ])
        .expect("parse gc-plan-check allowed");
        super::run_mantle_coord_command(allowed.command).expect("expired lease allows GC claim");
        let fence = super::load_host_fence(
            &state_root.join(super::MANTLE_COORD_DIR).join(super::GC_FENCES_SUBDIR),
            "britton-desktop",
        )
        .expect("load fence");
        assert_eq!(fence, 1);

        // 4. Record and list a flake-replay bundle.
        let bundle_hex = plan_hex("bundle-1");
        let rec = <Harness as clap::Parser>::try_parse_from([
            "mantle-coord",
            "replay-record",
            "--state-root",
            state_root_str,
            "--replay-id",
            "replay-001",
            "--schema",
            "aspen.mantle.flake-replay-index-entry.v1",
            "--host",
            "britton-desktop",
            "--repo",
            "OnixResearch/mantle",
            "--rev",
            "076dea2d4",
            "--target",
            ".#checks.x86_64-linux.ci",
            "--bundle-blake3",
            &bundle_hex,
            "--ticket",
            "blobaaabbbccc",
            "--now-ms",
            "7000",
            "--json",
        ])
        .expect("parse replay-record");
        super::run_mantle_coord_command(rec.command).expect("replay-record succeeds");

        let list = <Harness as clap::Parser>::try_parse_from([
            "mantle-coord",
            "replay-list",
            "--state-root",
            state_root_str,
            "--repo",
            "OnixResearch/mantle",
            "--host",
            "britton-desktop",
            "--json",
        ])
        .expect("parse replay-list");
        super::run_mantle_coord_command(list.command).expect("replay-list succeeds");
    }
}
