use super::*;

pub(super) const RUNNING_STATUS: &str = "running";

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Command {
    Init(Init),
    /// Issue a single-use, cluster-bound join token for onboarding a new node.
    IssueJoinToken(IssueJoinToken),
    /// Join a node into an initialized cluster by redeeming a single-use join token fail-closed.
    Join(Join),
    Start(Root),
    Status(Root),
    Stop(Root),
    HarnessRun(HarnessRun),
    HarnessVerify(HarnessVerify),
    FabricTransportRun(FabricTransportRun),
    FabricTransportVerify(FabricTransportVerify),
    #[command(name = "fabric-transport-listener-child", hide = true)]
    FabricTransportListenerChild(FabricTransportChild),
    #[command(name = "fabric-transport-client-child", hide = true)]
    FabricTransportClientChild(FabricTransportChild),
}

#[derive(Debug, clap::Args)]
pub(crate) struct IssueJoinToken {
    #[arg(long)]
    cluster_id: String,
    #[arg(long)]
    token_id: String,
    #[arg(long, default_value = "learner")]
    role: String,
    #[arg(long)]
    expires_at_epoch: u64,
    #[arg(long)]
    nonce_blake3: String,
    #[arg(long)]
    issuer_ref: String,
    #[arg(long)]
    cluster_secret_ref: String,
    #[arg(long)]
    out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Join {
    #[arg(long)]
    state_root: std::path::PathBuf,
    #[arg(long)]
    token_file: std::path::PathBuf,
    #[arg(long)]
    node_id: String,
    #[arg(long)]
    cluster_id: String,
    #[arg(long)]
    cluster_secret_ref: String,
    #[arg(long)]
    now_epoch: Option<u64>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Init {
    #[arg(long)]
    state_root: std::path::PathBuf,
    #[arg(long = "node")]
    nodes: Vec<String>,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Root {
    #[arg(long)]
    state_root: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct HarnessRun {
    #[arg(long)]
    fixture: std::path::PathBuf,
    #[arg(long)]
    state_root: std::path::PathBuf,
    #[arg(long)]
    run_dir: std::path::PathBuf,
    #[arg(long)]
    node_binary: Option<std::path::PathBuf>,
    /// Independently provisioned startup source trust installed in every node root after init.
    #[arg(long)]
    source_trust: Option<std::path::PathBuf>,
    #[arg(long, default_value_t = molten::cluster_harness::DEFAULT_CLUSTER_CHILD_TIMEOUT_MS)]
    child_timeout_ms: u64,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct HarnessVerify {
    #[arg(long)]
    run_dir: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FabricTransportRun {
    #[arg(long)]
    run_dir: std::path::PathBuf,
    #[arg(long)]
    process_binary: Option<std::path::PathBuf>,
    #[arg(long, default_value_t = molten::cluster_harness::DEFAULT_DISTINCT_PROCESS_TIMEOUT_MS)]
    child_timeout_ms: u64,
    #[arg(long)]
    force: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FabricTransportVerify {
    #[arg(long)]
    run_dir: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FabricTransportChild {
    #[arg(long)]
    run_dir: std::path::PathBuf,
}

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        Command::Init(input) => init(input),
        Command::IssueJoinToken(input) => issue_join_token(input),
        Command::Join(input) => join(input),
        Command::Start(input) => start(input),
        Command::Status(input) => status(input),
        Command::Stop(input) => stop(input),
        Command::HarnessRun(input) => harness_run(input),
        Command::HarnessVerify(input) => harness_verify(input),
        Command::FabricTransportRun(input) => fabric_transport_run(input),
        Command::FabricTransportVerify(input) => fabric_transport_verify(input),
        Command::FabricTransportListenerChild(input) => {
            molten::cluster_harness::run_distinct_process_listener_child(&input.run_dir)
        }
        Command::FabricTransportClientChild(input) => {
            molten::cluster_harness::run_distinct_process_client_child(&input.run_dir)
        }
    }
}

// r[impl molten.testing.receipt_first_cluster_harness.cli_receipt_surface]
fn harness_run(input: HarnessRun) -> molten::failures::Result<()> {
    let node_binary = input.node_binary.map_or_else(std::env::current_exe, Ok)?;
    let execution = molten::cluster_harness::execute(&molten::cluster_harness::ExecutionInput {
        fixture_path: input.fixture,
        state_root: input.state_root,
        output_directory: input.run_dir,
        node_binary,
        source_trust: input.source_trust,
        child_timeout_ms: input.child_timeout_ms,
        force: input.force,
    })?;
    println!(
        "cluster harness run decision={} parent={} verification={} run_dir={}",
        execution.decision,
        execution.parent_ref,
        execution.verification_ref,
        execution.output_directory.display()
    );
    if let Some(bundle_ref) = &execution.failure_bundle_ref {
        println!("cluster harness failure_bundle={bundle_ref} evidence_scope=diagnostic-only");
    }
    if execution.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster harness run denied: {}",
            execution.diagnostics.join(",")
        )));
    }
    Ok(())
}

// r[impl molten.testing.receipt_first_cluster_harness.run_artifact_directory]
fn harness_verify(input: HarnessVerify) -> molten::failures::Result<()> {
    let verification = molten::cluster_harness::verify_run_directory(&input.run_dir)?;
    println!(
        "cluster harness verify decision={} index={} verification={} run_dir={}",
        verification.decision,
        verification.index_ref,
        verification.receipt.verification_ref,
        input.run_dir.display()
    );
    if verification.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster harness verification denied: {}",
            verification.receipt.diagnostics.join(",")
        )));
    }
    Ok(())
}

// r[impl molten.fabric_transport.distinct_process_evidence]
fn fabric_transport_run(input: FabricTransportRun) -> molten::failures::Result<()> {
    let process_binary = input.process_binary.map_or_else(std::env::current_exe, Ok)?;
    let execution =
        molten::cluster_harness::execute_distinct_process_run(&molten::cluster_harness::DistinctProcessRunInput {
            run_directory: input.run_dir,
            process_binary,
            child_timeout_ms: input.child_timeout_ms,
            force: input.force,
            request_ref: molten::cluster_harness::DEFAULT_DISTINCT_PROCESS_REQUEST_REF.to_string(),
            payload: molten::cluster_harness::DEFAULT_DISTINCT_PROCESS_PAYLOAD.to_vec(),
        })?;
    println!(
        "fabric transport distinct-process run decision={} parent={} verification={} run_dir={}",
        execution.decision,
        execution.parent_ref,
        execution.verification_ref,
        execution.run_directory.display()
    );
    if execution.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric transport distinct-process run denied: {}",
            execution.diagnostics.join(",")
        )));
    }
    Ok(())
}

// r[impl molten.fabric_transport.distinct_process_evidence]
fn fabric_transport_verify(input: FabricTransportVerify) -> molten::failures::Result<()> {
    let verification = molten::cluster_harness::verify_distinct_process_run(&input.run_dir)?;
    println!(
        "fabric transport distinct-process verify decision={} parent={} verification={} run_dir={}",
        verification.decision,
        verification.parent_ref,
        verification.verification_ref,
        input.run_dir.display()
    );
    if verification.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric transport distinct-process verification denied: {}",
            verification.diagnostics.join(",")
        )));
    }
    Ok(())
}

fn init(input: Init) -> molten::failures::Result<()> {
    let plan = molten::cluster::plan(&input.state_root, &input.nodes)?;
    prepare_init(&plan, input.force)?;
    let mut initialized_count = 0usize;
    for node in &plan.nodes {
        let init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node.state_root,
            node_id: &node.node_id,
        })?;
        initialized_count += 1;
        println!(
            "cluster node init node={} state_root={} config={} identity_receipt={}",
            node.node_id,
            node.state_root.display(),
            init.config_ref,
            init.identity_receipt_ref
        );
    }
    write_manifest(&plan)?;
    println!("cluster init nodes={} state_root={}", initialized_count, plan.state_root.display());
    Ok(())
}

fn start(input: Root) -> molten::failures::Result<()> {
    let plan = read_plan(&input.state_root)?;
    for node in &plan.nodes {
        if let Some(status) = current_running_status(&node.state_root)? {
            println!(
                "cluster node start node={} state_root={} already_running=yes health={} control_receipt={}",
                node.node_id,
                node.state_root.display(),
                status.health_ref,
                status.control_receipt_ref
            );
            continue;
        }
        let run = molten::daemon_core::run_local(&molten::daemon_core::RunInput {
            state_root: &node.state_root,
        })?;
        println!(
            "cluster node start node={} state_root={} startup={} adapters={}",
            node.node_id,
            node.state_root.display(),
            run.startup_ref,
            run.adapter_receipt_refs.len()
        );
    }
    println!("cluster start nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    Ok(())
}

fn status(input: Root) -> molten::failures::Result<()> {
    let plan = read_plan(&input.state_root)?;
    for node in &plan.nodes {
        let status = molten::daemon_core::status_local(&molten::daemon_core::StatusInput {
            state_root: &node.state_root,
        })?;
        println!(
            "cluster node status node={} state_root={} status={} health={} control_receipt={}",
            node.node_id,
            node.state_root.display(),
            status.status,
            status.health_ref,
            status.control_receipt_ref
        );
    }
    println!("cluster status nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    Ok(())
}

fn stop(input: Root) -> molten::failures::Result<()> {
    let plan = read_plan(&input.state_root)?;
    for node in plan.nodes.iter().rev() {
        let stop = molten::daemon_core::stop_local(&molten::daemon_core::StopInput {
            state_root: &node.state_root,
        })?;
        println!(
            "cluster node stop node={} state_root={} shutdown={} control_receipt={}",
            node.node_id,
            node.state_root.display(),
            stop.shutdown_ref,
            stop.control_receipt_ref
        );
    }
    println!("cluster stop nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinTokenWire {
    token_id: String,
    cluster_id: String,
    role: String,
    expires_at_epoch: u64,
    nonce_blake3: String,
    issuer_ref: String,
    digest_blake3: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinLedgerWire {
    cluster_id: String,
    redemptions: Vec<JoinRedemptionWire>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinRedemptionWire {
    token_id: String,
    cluster_id: String,
    node_id: String,
    role: String,
    nonce_blake3: String,
    redeemed_at_epoch: u64,
    token_digest_blake3: String,
}

fn issue_join_token(input: IssueJoinToken) -> molten::failures::Result<()> {
    let role =
        molten::delegation::JoinRole::parse(&input.role).map_err(molten::delegation::authority_kernel_failure)?;
    let token = molten::delegation::ClusterJoinToken::issue(&molten::delegation::JoinTokenIssueInput {
        token_id: &input.token_id,
        cluster_id: &input.cluster_id,
        role,
        expires_at_epoch: input.expires_at_epoch,
        nonce_blake3: &input.nonce_blake3,
        issuer_ref: &input.issuer_ref,
        cluster_secret_ref: &input.cluster_secret_ref,
    })
    .map_err(molten::delegation::authority_kernel_failure)?;
    let wire = JoinTokenWire {
        token_id: token.token_id,
        cluster_id: token.cluster_id,
        role: String::from(token.role.as_str()),
        expires_at_epoch: token.expires_at_epoch,
        nonce_blake3: token.nonce_blake3,
        issuer_ref: token.issuer_ref,
        digest_blake3: token.digest_blake3,
    };
    let encoded = serde_json::to_string_pretty(&wire)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    if let Some(out) = input.out.as_ref() {
        crate::cli::shared::io::write_file(out, &encoded)?;
    } else {
        println!("{encoded}");
    }
    Ok(())
}

const MAX_JOIN_TOKEN_BYTES: u64 = 64 * 1024;
const MAX_JOIN_LEDGER_BYTES: u64 = 16 * 1024 * 1024;

struct JoinLedgerLock {
    path: std::path::PathBuf,
}

impl JoinLedgerLock {
    fn acquire(state_root: &std::path::Path) -> molten::failures::Result<Self> {
        let lock_path = state_root.join(".join-ledger.lock");
        if let Ok(meta) = std::fs::symlink_metadata(&lock_path)
            && meta.file_type().is_symlink()
        {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "join-ledger lock path {} must not be a symlink",
                lock_path.display()
            )));
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&lock_path).map_err(|err| {
            molten::failures::Failure::invalid_harness(format!(
                "cannot acquire exclusive join-ledger lock {}: {err}",
                lock_path.display()
            ))
        })?;
        Ok(Self { path: lock_path })
    }
}

impl Drop for JoinLedgerLock {
    fn drop(&mut self) {
        drop(std::fs::remove_file(&self.path));
    }
}

fn read_bounded_regular_text(path: &std::path::Path, max_bytes: u64) -> molten::failures::Result<String> {
    use std::io::Read as _;

    let meta = std::fs::symlink_metadata(path).map_err(molten::failures::Failure::from)?;
    if meta.file_type().is_symlink() {
        return Err(molten::failures::Failure::invalid_harness(format!("refusing symlink path {}", path.display())));
    }
    if !meta.file_type().is_file() {
        return Err(molten::failures::Failure::invalid_harness(format!("expected regular file at {}", path.display())));
    }
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if (bytes.len() as u64) > max_bytes {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "{} exceeds {max_bytes}-byte bound",
            path.display()
        )));
    }
    String::from_utf8(bytes).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("{} is not valid UTF-8: {err}", path.display()))
    })
}

fn write_atomic_0600(path: &std::path::Path, contents: &[u8]) -> molten::failures::Result<()> {
    use std::io::Write as _;

    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "refusing to overwrite symlink at {}",
            path.display()
        )));
    }
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("atomic write target requires a parent dir"))?;
    let leaf = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("atomic write target requires valid UTF-8 leaf"))?;
    let temp_path = parent.join(format!(".{leaf}.tmp.{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp_path).map_err(molten::failures::Failure::from)?;
    if let Err(err) = file.write_all(contents).and_then(|()| file.sync_all()) {
        drop(file);
        drop(std::fs::remove_file(&temp_path));
        return Err(molten::failures::Failure::from(err));
    }
    drop(file);
    if let Err(err) = std::fs::rename(&temp_path, path) {
        drop(std::fs::remove_file(&temp_path));
        return Err(molten::failures::Failure::from(err));
    }
    Ok(())
}

fn join(input: Join) -> molten::failures::Result<()> {
    let raw = read_bounded_regular_text(&input.token_file, MAX_JOIN_TOKEN_BYTES)?;
    let wire: JoinTokenWire = serde_json::from_str(&raw)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("invalid join token JSON: {err}")))?;
    let role = molten::delegation::JoinRole::parse(&wire.role).map_err(molten::delegation::authority_kernel_failure)?;
    let token = molten::delegation::ClusterJoinToken {
        token_id: wire.token_id,
        cluster_id: wire.cluster_id,
        role,
        expires_at_epoch: wire.expires_at_epoch,
        nonce_blake3: wire.nonce_blake3,
        issuer_ref: wire.issuer_ref,
        digest_blake3: wire.digest_blake3,
    };

    std::fs::create_dir_all(&input.state_root).map_err(molten::failures::Failure::from)?;
    let _ledger_lock = JoinLedgerLock::acquire(&input.state_root)?;

    let ledger_path = input.state_root.join("join-ledger.json");
    let mut ledger = molten::delegation::JoinTokenLedger::new(&input.cluster_id, &input.cluster_secret_ref)
        .map_err(molten::delegation::authority_kernel_failure)?;
    match std::fs::symlink_metadata(&ledger_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "join-ledger {} must not be a symlink",
                    ledger_path.display()
                )));
            }
            let ledger_raw = read_bounded_regular_text(&ledger_path, MAX_JOIN_LEDGER_BYTES)?;
            let saved: JoinLedgerWire = serde_json::from_str(&ledger_raw).map_err(|err| {
                molten::failures::Failure::invalid_harness(format!("invalid join-ledger JSON: {err}"))
            })?;
            if saved.cluster_id != input.cluster_id {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "join-ledger cluster_id `{}` does not match expected cluster `{}`",
                    saved.cluster_id, input.cluster_id
                )));
            }
            for rec in saved.redemptions {
                let rec_role = molten::delegation::JoinRole::parse(&rec.role)
                    .map_err(molten::delegation::authority_kernel_failure)?;
                ledger
                    .record_persisted_redemption(molten::delegation::JoinTokenRedemption {
                        token_id: rec.token_id,
                        cluster_id: rec.cluster_id,
                        node_id: rec.node_id,
                        role: rec_role,
                        nonce_blake3: rec.nonce_blake3,
                        redeemed_at_epoch: rec.redeemed_at_epoch,
                        token_digest_blake3: rec.token_digest_blake3,
                    })
                    .map_err(molten::delegation::authority_kernel_failure)?;
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(molten::failures::Failure::from(err)),
    }

    let now_epoch = match input.now_epoch {
        Some(epoch) => epoch,
        None => current_unix_epoch_secs()?,
    };
    let receipt = ledger
        .redeem(&token, &input.node_id, now_epoch)
        .map_err(molten::delegation::authority_kernel_failure)?;

    let persisted = JoinLedgerWire {
        cluster_id: input.cluster_id,
        redemptions: ledger
            .redemptions()
            .into_iter()
            .map(|r| JoinRedemptionWire {
                token_id: r.token_id,
                cluster_id: r.cluster_id,
                node_id: r.node_id,
                role: String::from(r.role.as_str()),
                nonce_blake3: r.nonce_blake3,
                redeemed_at_epoch: r.redeemed_at_epoch,
                token_digest_blake3: r.token_digest_blake3,
            })
            .collect(),
    };
    let encoded_ledger = serde_json::to_string_pretty(&persisted)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    write_atomic_0600(&ledger_path, encoded_ledger.as_bytes())?;

    let node_root = input.state_root.join("nodes").join(&input.node_id);
    if molten::daemon_core::inspect_node_lifecycle_state(&node_root) == molten::daemon_core::NodeLifecycleState::Empty {
        let _init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node_root,
            node_id: &input.node_id,
        })?;
    }

    println!(
        "cluster join ok cluster={} node={} role={} token={} digest={}",
        receipt.cluster_id,
        receipt.node_id,
        receipt.role.as_str(),
        receipt.token_id,
        receipt.token_digest_blake3,
    );
    Ok(())
}

fn current_unix_epoch_secs() -> molten::failures::Result<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|dur| dur.as_secs())
        .map_err(|err| {
            molten::failures::Failure::invalid_harness(format!(
                "system clock is before UNIX_EPOCH; refusing join token expiry check: {err}"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const ISSUER_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
    const NONCE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn write_sample_token(path: &std::path::Path) {
        issue_join_token(IssueJoinToken {
            cluster_id: String::from("aspen-prod"),
            token_id: String::from("join-01"),
            role: String::from("learner"),
            expires_at_epoch: 5_000,
            nonce_blake3: String::from(NONCE_REF),
            issuer_ref: String::from(ISSUER_REF),
            cluster_secret_ref: String::from(SECRET_REF),
            out: Some(path.to_path_buf()),
        })
        .expect("issue sample join token");
    }

    #[test]
    fn cluster_join_rejects_mismatched_empty_ledger_and_replays() {
        let dir = tempfile::tempdir().expect("tempdir");
        let token_path = dir.path().join("token.json");
        write_sample_token(&token_path);

        // Empty ledger belonging to a different cluster MUST fail closed.
        let wrong_root = dir.path().join("wrong-cluster");
        std::fs::create_dir_all(&wrong_root).expect("mkdir");
        std::fs::write(wrong_root.join("join-ledger.json"), r#"{"cluster_id":"aspen-other","redemptions":[]}"#)
            .expect("write mismatched empty ledger");
        assert!(
            join(Join {
                state_root: wrong_root,
                token_file: token_path.clone(),
                node_id: String::from("node-2"),
                cluster_id: String::from("aspen-prod"),
                cluster_secret_ref: String::from(SECRET_REF),
                now_epoch: Some(1_000),
            })
            .is_err()
        );

        // Valid join succeeds and persists ledger atomically; replay fails closed.
        let good_root = dir.path().join("good-cluster");
        join(Join {
            state_root: good_root.clone(),
            token_file: token_path.clone(),
            node_id: String::from("node-2"),
            cluster_id: String::from("aspen-prod"),
            cluster_secret_ref: String::from(SECRET_REF),
            now_epoch: Some(1_000),
        })
        .expect("first join");
        assert!(good_root.join("join-ledger.json").is_file());
        assert!(!good_root.join(".join-ledger.lock").exists());

        assert!(
            join(Join {
                state_root: good_root,
                token_file: token_path,
                node_id: String::from("node-3"),
                cluster_id: String::from("aspen-prod"),
                cluster_secret_ref: String::from(SECRET_REF),
                now_epoch: Some(1_001),
            })
            .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn cluster_join_rejects_symlink_token_and_symlink_ledger() {
        let dir = tempfile::tempdir().expect("tempdir");
        let real_token = dir.path().join("real-token.json");
        write_sample_token(&real_token);
        let sym_token = dir.path().join("sym-token.json");
        std::os::unix::fs::symlink(&real_token, &sym_token).expect("symlink token");

        let state_root = dir.path().join("state");
        assert!(
            join(Join {
                state_root: state_root.clone(),
                token_file: sym_token,
                node_id: String::from("node-2"),
                cluster_id: String::from("aspen-prod"),
                cluster_secret_ref: String::from(SECRET_REF),
                now_epoch: Some(1_000),
            })
            .is_err()
        );

        std::fs::create_dir_all(&state_root).expect("mkdir state");
        let decoy = dir.path().join("decoy.json");
        std::fs::write(&decoy, r#"{"cluster_id":"aspen-prod","redemptions":[]}"#).expect("decoy");
        std::os::unix::fs::symlink(&decoy, state_root.join("join-ledger.json")).expect("symlink ledger");
        assert!(
            join(Join {
                state_root,
                token_file: real_token,
                node_id: String::from("node-2"),
                cluster_id: String::from("aspen-prod"),
                cluster_secret_ref: String::from(SECRET_REF),
                now_epoch: Some(1_000),
            })
            .is_err()
        );
    }
}
