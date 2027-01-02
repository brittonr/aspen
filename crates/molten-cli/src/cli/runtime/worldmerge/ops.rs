use molten::world_commit::WorldCommitPublicationPort;

use super::*;

const MAX_ANCESTRY_COMMITS: usize = 4_096;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub enum WorldMergeCommand {
    Diff {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        base: String,
        #[arg(long)]
        left: String,
        #[arg(long)]
        right: String,
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    MergePlan {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        base: String,
        #[arg(long)]
        left: String,
        #[arg(long)]
        right: String,
        #[arg(long)]
        profile_ref: String,
        #[arg(long)]
        policy_ref: String,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    ConflictInspect {
        #[arg(long)]
        conflict: std::path::PathBuf,
    },
    MergePublish {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        plan: std::path::PathBuf,
    },
}

pub fn run_world_merge_command(command: WorldMergeCommand) -> molten::failures::Result<()> {
    match command {
        WorldMergeCommand::Diff {
            state_root,
            base,
            left,
            right,
            out,
        } => diff(
            &state_root,
            ThreeWayRefs {
                base: &base,
                left: &left,
                right: &right,
            },
            out.as_deref(),
        ),
        WorldMergeCommand::MergePlan {
            state_root,
            base,
            left,
            right,
            profile_ref,
            policy_ref,
            out,
        } => plan(PlanInput {
            state_root,
            base,
            left,
            right,
            profile_ref,
            policy_ref,
            out,
        }),
        WorldMergeCommand::ConflictInspect { conflict } => inspect_conflict(&conflict),
        WorldMergeCommand::MergePublish { state_root, plan } => publish(&state_root, &plan),
    }
}

struct ThreeWayRefs<'a> {
    base: &'a str,
    left: &'a str,
    right: &'a str,
}

fn diff(
    state_root: &std::path::Path,
    refs: ThreeWayRefs<'_>,
    out: Option<&std::path::Path>,
) -> molten::failures::Result<()> {
    let (_, request) = load_request(state_root, refs, default_profile()?)?;
    let report = molten_core::world_merge::delta_join_roots(&request)
        .map_err(|issues| molten::failures::Failure::invalid_harness(format!("world diff denied: {issues:?}")))?;
    let canonical = molten::world_merge::canonical_join_diff(&report)?;
    if let Some(out) = out {
        std::fs::write(out, &canonical.bytes)?;
    }
    println!("diff_ref={}", canonical.report_ref);
    for root in report.roots {
        println!("root.{}={}", root.kind.as_str(), root.class.as_str());
    }
    Ok(())
}

struct PlanInput {
    state_root: std::path::PathBuf,
    base: String,
    left: String,
    right: String,
    profile_ref: String,
    policy_ref: String,
    out: std::path::PathBuf,
}

fn plan(input: PlanInput) -> molten::failures::Result<()> {
    let profile = conservative_profile(ProfileRefs {
        profile_ref: &input.profile_ref,
        policy_ref: &input.policy_ref,
    })?;
    let refs = ThreeWayRefs {
        base: &input.base,
        left: &input.left,
        right: &input.right,
    };
    let (_, request) = load_request(&input.state_root, refs, profile)?;
    let plan = molten_core::world_merge::plan_join(request, Vec::new(), None).map_err(|issues| {
        molten::failures::Failure::invalid_harness(format!("world merge planning denied: {issues:?}"))
    })?;
    let canonical = molten::world_merge::canonical_join_plan(&plan)?;
    std::fs::write(&input.out, &canonical.bytes)?;
    println!("plan_ref={}", plan.plan_ref);
    println!("plan_artifact_ref={}", canonical.plan_ref);
    println!("conflict_count={}", plan.conflicts.len());
    println!("mutation=not-performed");
    Ok(())
}

fn inspect_conflict(path: &std::path::Path) -> molten::failures::Result<()> {
    let bytes = std::fs::read(path)?;
    let decoded = molten::codec::strict_canonical_decode(&bytes)?;
    println!("conflict_ref={}", decoded.value_ref);
    println!("{}", molten::codec::to_text(&decoded.value)?);
    Ok(())
}

fn publish(state_root: &std::path::Path, plan: &std::path::Path) -> molten::failures::Result<()> {
    let _root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let bytes = std::fs::read(plan)?;
    let decoded = molten::codec::strict_canonical_decode(&bytes)?;
    println!("plan_artifact_ref={}", decoded.value_ref);
    println!("decision=denied");
    println!("issue=current-merge-authority-adapter-unavailable");
    Err(molten::failures::Failure::invalid_harness(
        "standalone merge publication is disabled until authority, migration, and handler adapters are composed",
    ))
}

fn load_request(
    state_root: &std::path::Path,
    refs: ThreeWayRefs<'_>,
    profile: molten_core::world_merge::JoinProfile,
) -> molten::failures::Result<(molten::world_commit::LocalRevisionArchive, molten_core::world_merge::JoinRequest)> {
    let base_ref = parse_commit_ref(refs.base)?;
    let left_ref = parse_commit_ref(refs.left)?;
    let right_ref = parse_commit_ref(refs.right)?;
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    let store = molten::world_commit::LocalRevisionArchive::open(&storage)?;
    let base_commit = load_commit(&store, &base_ref)?;
    let left_commit = load_commit(&store, &left_ref)?;
    let right_commit = load_commit(&store, &right_ref)?;
    let is_left_descendant = is_ancestor(&store, &base_ref, &left_commit)?;
    let is_right_descendant = is_ancestor(&store, &base_ref, &right_commit)?;
    let roots = root_inputs(&base_commit, &left_commit, &right_commit)?;
    Ok((store, molten_core::world_merge::JoinRequest {
        base_head: base_ref,
        source_heads: vec![left_ref, right_ref],
        common_ancestor_verified: is_left_descendant && is_right_descendant,
        common_ancestor_ambiguous: false,
        roots,
        profile,
        bounds: molten_core::world_merge::JoinBounds::standard(),
    }))
}

fn load_commit(
    store: &molten::world_commit::LocalRevisionArchive,
    reference: &molten_core::world_commit::WorldCommitRef,
) -> molten::failures::Result<molten::world_commit::CanonicalRevision> {
    let bytes = store
        .read_commit(reference)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("world commit read failed: {error}")))?;
    molten::world_commit::parse_canonical_revision_with_ref(&bytes, reference, &operator_world_bounds())
}

fn is_ancestor(
    store: &molten::world_commit::LocalRevisionArchive,
    ancestor: &molten_core::world_commit::WorldCommitRef,
    candidate: &molten::world_commit::CanonicalRevision,
) -> molten::failures::Result<bool> {
    if &candidate.commit_ref == ancestor {
        return Ok(true);
    }
    let mut queue = std::collections::VecDeque::from(candidate.core.parents.clone());
    let mut seen = std::collections::BTreeSet::new();
    while let Some(reference) = queue.pop_front() {
        if &reference == ancestor {
            return Ok(true);
        }
        if !seen.insert(reference.clone()) {
            continue;
        }
        if seen.len() > MAX_ANCESTRY_COMMITS {
            return Err(molten::failures::Failure::invalid_harness("world merge ancestry exceeds its bound"));
        }
        let parent = load_commit(store, &reference)?;
        queue.extend(parent.core.parents);
    }
    Ok(false)
}

fn root_inputs(
    base: &molten::world_commit::CanonicalRevision,
    left: &molten::world_commit::CanonicalRevision,
    right: &molten::world_commit::CanonicalRevision,
) -> molten::failures::Result<Vec<molten_core::world_merge::JoinRootInput>> {
    let base_roots = roots_by_kind(base);
    let left_roots = roots_by_kind(left);
    let right_roots = roots_by_kind(right);
    let kinds = base_roots
        .keys()
        .chain(left_roots.keys())
        .chain(right_roots.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let base_schema = schema_for(base)?;
    let left_schema = schema_for(left)?;
    let right_schema = schema_for(right)?;
    Ok(kinds
        .into_iter()
        .map(|kind| molten_core::world_merge::JoinRootInput {
            kind,
            base: merge_value(base_roots.get(&kind), base_schema.clone()),
            left: merge_value(left_roots.get(&kind), left_schema.clone()),
            right: merge_value(right_roots.get(&kind), right_schema.clone()),
        })
        .collect())
}

fn roots_by_kind(
    commit: &molten::world_commit::CanonicalRevision,
) -> std::collections::BTreeMap<molten_core::world_commit::RootKind, molten_core::world_commit::RevisionRootRef> {
    commit.core.roots.iter().map(|root| (root.kind(), root.clone())).collect()
}

fn schema_for(
    commit: &molten::world_commit::CanonicalRevision,
) -> molten::failures::Result<Option<molten_core::world_merge::WorldMergeSchemaRef>> {
    commit
        .core
        .roots
        .iter()
        .find(|root| root.kind() == molten_core::world_commit::RootKind::Schema)
        .map(|root| {
            molten_core::world_merge::WorldMergeSchemaRef::new(root.as_str().to_string()).map_err(|error| {
                molten::failures::Failure::invalid_harness(format!("invalid merge schema ref: {error}"))
            })
        })
        .transpose()
}

fn merge_value(
    root: Option<&molten_core::world_commit::RevisionRootRef>,
    schema_ref: Option<molten_core::world_merge::WorldMergeSchemaRef>,
) -> molten_core::world_merge::JoinValue {
    molten_core::world_merge::JoinValue {
        root: root.cloned(),
        schema_ref,
        available: true,
        canonical_bytes: None,
        keyed_values: std::collections::BTreeMap::new(),
    }
}

fn default_profile() -> molten::failures::Result<molten_core::world_merge::JoinProfile> {
    conservative_profile(ProfileRefs {
        profile_ref: &reference("diff-profile"),
        policy_ref: &reference("diff-policy"),
    })
}
