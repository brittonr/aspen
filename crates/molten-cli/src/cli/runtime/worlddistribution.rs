use molten::world_head::WorldHeadConflictPort;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum WorldDistributionCommand {
    SyncPlan {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        commit: String,
        #[arg(long)]
        epoch_ref: String,
        #[arg(long)]
        policy_ref: String,
        #[arg(long)]
        generation: u64,
        #[arg(long)]
        assume_missing: bool,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    Sync {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        commit: String,
    },
    Resume {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        commit: String,
        #[arg(long)]
        progress: std::path::PathBuf,
    },
    ClosureInspect {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        commit: String,
    },
    ClaimsInspect {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        branch: String,
    },
    PinsInspect {
        #[arg(long)]
        retention_root: std::path::PathBuf,
        #[arg(long)]
        object_ref: String,
    },
    RetentionExplain {
        #[arg(long)]
        retention_root: std::path::PathBuf,
        #[arg(long)]
        object_ref: String,
        #[arg(long)]
        object_kind: Option<String>,
        #[arg(long)]
        retention_class: Option<String>,
    },
}

pub(crate) fn run_world_distribution_command(command: WorldDistributionCommand) -> molten::failures::Result<()> {
    match command {
        WorldDistributionCommand::SyncPlan {
            state_root,
            commit,
            epoch_ref,
            policy_ref,
            generation,
            assume_missing,
            out,
        } => sync_plan(SyncPlanInput {
            state_root,
            commit,
            epoch_ref,
            policy_ref,
            generation,
            assume_missing,
            out,
        }),
        WorldDistributionCommand::Sync { state_root, commit } => unavailable_sync(&state_root, &commit, None),
        WorldDistributionCommand::Resume {
            state_root,
            commit,
            progress,
        } => unavailable_sync(&state_root, &commit, Some(&progress)),
        WorldDistributionCommand::ClosureInspect { state_root, commit } => closure_inspect(&state_root, &commit),
        WorldDistributionCommand::ClaimsInspect { state_root, branch } => claims_inspect(&state_root, &branch),
        WorldDistributionCommand::PinsInspect {
            retention_root,
            object_ref,
        } => retention_explain(&retention_root, &object_ref, None, None, true),
        WorldDistributionCommand::RetentionExplain {
            retention_root,
            object_ref,
            object_kind,
            retention_class,
        } => retention_explain(&retention_root, &object_ref, object_kind.as_deref(), retention_class.as_deref(), false),
    }
}

struct SyncPlanInput {
    state_root: std::path::PathBuf,
    commit: String,
    epoch_ref: String,
    policy_ref: String,
    generation: u64,
    assume_missing: bool,
    out: std::path::PathBuf,
}

fn sync_plan(input: SyncPlanInput) -> molten::failures::Result<()> {
    let commit = parse_commit_ref(&input.commit)?;
    let projection = local_projection(&input.state_root, &commit)?;
    let inventory = if input.assume_missing {
        Vec::new()
    } else {
        projection.objects.iter().map(|object| object.object_ref.clone()).collect()
    };
    let plan = molten_core::world_distribution::plan_replica_bundle(
        &projection,
        &molten_core::world_distribution::ReplicaSyncContext {
            inventory,
            progress: None,
            peers: Vec::new(),
            epoch_ref: molten_core::dag_sync::DagEpochRef::new(input.epoch_ref).map_err(|error| {
                molten::failures::Failure::invalid_harness(format!("invalid sync epoch ref: {error:?}"))
            })?,
            generation: input.generation,
            policy_ref: molten_core::dag_sync::DagPolicyRef::new(input.policy_ref).map_err(|error| {
                molten::failures::Failure::invalid_harness(format!("invalid sync policy ref: {error:?}"))
            })?,
            strategy: molten_core::dag_sync::GraphPullStrategy::Resumable,
            bounds: dag_bounds(),
        },
    )
    .map_err(|issues| molten::failures::Failure::invalid_harness(format!("world sync planning denied: {issues:?}")))?;
    let canonical = molten::world_distribution::canonical_closure_plan(&plan)?;
    debug_assert!(plan.complete || !plan.missing.is_empty(), "incomplete sync plan must list missing refs");
    debug_assert!(!canonical.bytes.is_empty(), "canonical sync plan bytes must be non-empty");
    std::fs::write(&input.out, &canonical.bytes)?;
    println!("commit_ref={}", projection.requested);
    println!("plan_ref={}", plan.shared_plan.plan_ref);
    println!("complete={}", plan.complete);
    println!("missing={}", plan.missing.len());
    println!("activation_authorized=false");
    println!("plan_out={}", input.out.display());
    Ok(())
}

fn closure_inspect(state_root: &std::path::Path, commit: &str) -> molten::failures::Result<()> {
    let commit = parse_commit_ref(commit)?;
    let projection = local_projection(state_root, &commit)?;
    println!("commit_ref={}", projection.requested);
    println!("objects={}", projection.objects.len());
    println!("total_bytes={}", projection.total_bytes);
    for object in projection.objects {
        println!("object.{}.{}={}", object.domain.as_str(), object.encoded_bytes, object.object_ref.as_str());
    }
    println!("activation_authorized=false");
    Ok(())
}

fn unavailable_sync(
    state_root: &std::path::Path,
    commit: &str,
    progress: Option<&std::path::Path>,
) -> molten::failures::Result<()> {
    let commit = parse_commit_ref(commit)?;
    let _projection = local_projection(state_root, &commit)?;
    if let Some(progress) = progress {
        let bytes = std::fs::read(progress)?;
        let _ = molten::codec::strict_canonical_decode(&bytes)?;
    }
    println!("commit_ref={commit}");
    println!("decision=denied");
    println!("issue=current-authority-and-peer-transport-adapters-unavailable");
    Err(molten::failures::Failure::invalid_harness(
        "standalone world synchronization is disabled until current authority, resource, peer, and content adapters are composed",
    ))
}

fn claims_inspect(state_root: &std::path::Path, branch: &str) -> molten::failures::Result<()> {
    let branch = molten_core::world_head::TipBranchId::new(branch)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("invalid world branch: {error}")))?;
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    let store = molten::world_head::LocalTipLedger::open(&storage)?;
    let conflicts = store
        .read_conflicts(&branch)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("read world claim conflicts: {error}")))?;
    println!("branch={branch}");
    println!("conflicts={}", conflicts.len());
    for conflict in conflicts {
        println!("conflict_ref={}", molten::codec::content_ref_from_bytes(&conflict));
    }
    println!("selection=not-performed");
    Ok(())
}

fn retention_explain(
    root: &std::path::Path,
    object_ref: &str,
    object_kind: Option<&str>,
    retention_class: Option<&str>,
    pins_only: bool,
) -> molten::failures::Result<()> {
    let explain = molten::custody::explain_candidate(molten::custody::CandidateExplainInput {
        root,
        object_ref,
        object_kind,
        retention_class,
        action: None,
        subsystem: Some("world-distribution"),
    })?;
    debug_assert!(!explain.object_ref.is_empty(), "retention explain object_ref must be non-empty");
    debug_assert!(!explain.explain_ref.is_empty(), "retention explain ref must be non-empty");
    println!("object_ref={}", explain.object_ref);
    println!("pin_count={}", explain.pin_refs.len());
    for pin in explain.pin_refs {
        println!("pin_ref={pin}");
    }
    if !pins_only {
        println!("explain_ref={}", explain.explain_ref);
        println!("gc_plan_count={}", explain.gc_plan_refs.len());
        println!("remote_clearance_count={}", explain.remote_clearance_refs.len());
    }
    println!("deletion_authorized=false");
    Ok(())
}

fn local_projection(
    state_root: &std::path::Path,
    commit: &molten_core::world_commit::WorldCommitRef,
) -> molten::failures::Result<molten_core::world_distribution::ReplicaDagProjection> {
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    let store = molten::world_commit::LocalRevisionArchive::open(&storage)?;
    molten::world_distribution::load_replica_dag_projection(&store, commit, &world_bounds())
}

fn parse_commit_ref(value: &str) -> molten::failures::Result<molten_core::world_commit::WorldCommitRef> {
    molten_core::world_commit::WorldCommitRef::new(value.to_string())
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("invalid world commit ref: {error:?}")))
}

fn world_bounds() -> molten_core::world_commit::RevisionBounds {
    molten_core::world_commit::RevisionBounds {
        max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: molten_core::world_distribution::MAX_WORLD_DISTRIBUTION_OBJECTS,
    }
}

fn dag_bounds() -> molten_core::dag_sync::GraphBounds {
    molten_core::dag_sync::GraphBounds {
        max_nodes: molten_core::world_distribution::MAX_WORLD_DISTRIBUTION_OBJECTS,
        max_edges: molten_core::dag_sync::MAX_DAG_EDGES,
        max_roots: molten_core::dag_sync::MAX_DAG_ROOTS,
        max_depth: molten_core::dag_sync::MAX_DAG_DEPTH,
        max_bytes: molten_core::world_distribution::MAX_WORLD_DISTRIBUTION_BYTES,
        max_steps: molten_core::world_distribution::MAX_WORLD_DISTRIBUTION_OBJECTS,
        max_peers: molten_core::dag_sync::MAX_DAG_PEERS,
    }
}
