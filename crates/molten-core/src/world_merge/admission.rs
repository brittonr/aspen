use super::WorldMergeHandler;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const MINIMUM_SOURCE_HEADS: usize = 2;

pub fn plan_join(
    mut request: super::JoinRequest,
    materializations: Vec<super::MaterializedJoinEvolution>,
    handler: Option<&dyn WorldMergeHandler>,
) -> Result<super::JoinPlan, Vec<super::JoinIssue>> {
    let (original_ref, migrations) = super::migration::preparation::prepare_values(&mut request, materializations)?;
    let maximum_roots =
        usize::try_from(request.bounds.max_roots).map_err(|_| vec![super::JoinIssue::InvalidBounds("max_roots")])?;
    let maximum_conflicts = usize::try_from(request.bounds.max_conflicts)
        .map_err(|_| vec![super::JoinIssue::InvalidBounds("max_conflicts")])?;
    let (mut outputs, mut conflicts, mut reduction_issues) = reduce_roots(&request, handler, JoinLimits {
        maximum_roots,
        maximum_conflicts,
    });
    if !reduction_issues.is_empty() {
        reduction_issues.sort();
        reduction_issues.dedup();
        return Err(reduction_issues);
    }
    conflicts.sort_by(|left, right| {
        left.kind.cmp(&right.kind).then(left.key.cmp(&right.key)).then(left.code.cmp(right.code))
    });
    let mut source_heads = core::mem::take(&mut request.source_heads);
    source_heads.sort();
    super::migration::preparation::restore_generated_outputs(&mut request, &migrations, &mut outputs)
        .map_err(|issue| vec![issue])?;
    let plan_ref = super::planning::identity::identify_plan(super::planning::identity::PlanDigestInput {
        original_request: &original_ref,
        base_head: &request.base_head,
        source_heads: &source_heads,
        outputs: &outputs,
        conflicts: &conflicts,
        migrations: &migrations,
    })
    .map_err(|issue| vec![issue])?;
    debug_assert!(source_heads.windows(2).all(|pair| pair[0] <= pair[1]));
    debug_assert!(outputs.len() <= maximum_roots);
    Ok(super::JoinPlan {
        plan_ref,
        base_head: request.base_head,
        source_heads,
        outputs,
        conflicts,
        migrations,
        original_request_ref: original_ref,
    })
}

struct JoinLimits {
    maximum_roots: usize,
    maximum_conflicts: usize,
}

fn reduce_roots(
    request: &super::JoinRequest,
    handler: Option<&dyn WorldMergeHandler>,
    limits: JoinLimits,
) -> (Vec<super::JoinMergedRoot>, Vec<super::JoinConflict>, Vec<super::JoinIssue>) {
    let mut roots = request.roots.iter().collect::<Vec<_>>();
    roots.sort_by_key(|root| root.kind);
    let mut outputs = Vec::with_capacity(limits.maximum_roots.min(roots.len()));
    let mut conflicts = Vec::with_capacity(limits.maximum_conflicts.min(roots.len()));
    let mut issues = Vec::with_capacity(roots.len());
    for root in &roots {
        let mut reduction = JoinReduction {
            outputs: &mut outputs,
            conflicts: &mut conflicts,
            issues: &mut issues,
        };
        reduce_root(request, root, handler, &mut reduction);
        if outputs.len() > limits.maximum_roots {
            issues.push(super::JoinIssue::RootLimitExceeded);
            break;
        }
        if conflicts.len() > limits.maximum_conflicts {
            issues.push(super::JoinIssue::ConflictLimitExceeded);
            break;
        }
    }
    debug_assert!(roots.windows(2).all(|pair| pair[0].kind <= pair[1].kind));
    debug_assert!(
        !issues.is_empty() || (outputs.len() <= limits.maximum_roots && conflicts.len() <= limits.maximum_conflicts)
    );
    (outputs, conflicts, issues)
}

struct JoinReduction<'a> {
    outputs: &'a mut Vec<super::JoinMergedRoot>,
    conflicts: &'a mut Vec<super::JoinConflict>,
    issues: &'a mut Vec<super::JoinIssue>,
}

fn reduce_root(
    request: &super::JoinRequest,
    root: &super::JoinRootInput,
    handler: Option<&dyn WorldMergeHandler>,
    reduction: &mut JoinReduction<'_>,
) {
    // Runtime sensitivity, material availability, schema admission, and the declared profile
    // mode are checked before any equality shortcut: equal references neither make
    // runtime-sensitive state mergeable nor admit a root kind the profile excludes.
    // r[impl molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    if root.left.root.is_none() && root.right.root.is_none() {
        super::planning::absence::reduce_absent(request, root, reduction.outputs, reduction.issues);
        return;
    }
    if is_runtime_sensitive(root.kind) {
        reduction.issues.push(super::JoinIssue::RuntimeSensitiveRoot(root.kind));
        return;
    }
    if let Err(issue) = validate_schema_intake(request, root) {
        reduction.issues.push(issue);
        return;
    }
    let Some(mode) = request.profile.root_modes.get(&root.kind).copied() else {
        reduction.issues.push(super::JoinIssue::ModeNotDeclared(root.kind));
        return;
    };
    debug_assert!(!is_runtime_sensitive(root.kind));
    debug_assert!(root.left.root.is_some() || root.right.root.is_some());
    if root.left.root == root.right.root {
        if mode == super::JoinMode::ApplicationHandler
            && let Err(issue) = super::planning::application::admitted_handler_profile(request, root)
        {
            reduction.issues.push(issue);
            return;
        }
        if let Some(selected) = root.left.root.clone() {
            reduction.outputs.push(selected_output(root.kind, selected));
        }
        return;
    }
    match mode {
        super::JoinMode::IdenticalOnly => {
            add_identical(root, reduction.outputs, reduction.conflicts);
        }
        super::JoinMode::AncestorReplacement => {
            add_ancestor_replacement(root, reduction.outputs, reduction.conflicts);
        }
        super::JoinMode::KeyedDurableValues => {
            super::planning::keyed::add_indexed(
                request,
                root,
                reduction.outputs,
                reduction.conflicts,
                reduction.issues,
            );
        }
        super::JoinMode::ApplicationHandler => {
            super::planning::application::add_apply_handler(
                request,
                root,
                handler,
                reduction.outputs,
                reduction.issues,
            );
        }
    }
}

pub(super) fn validate_request(request: &super::JoinRequest) -> Vec<super::JoinIssue> {
    let mut issues = Vec::with_capacity(8);
    if request.bounds.max_roots == 0 {
        issues.push(super::JoinIssue::InvalidBounds("max_roots"));
    }
    if request.bounds.max_keys == 0 {
        issues.push(super::JoinIssue::InvalidBounds("max_keys"));
    }
    if request.bounds.max_value_bytes == 0 {
        issues.push(super::JoinIssue::InvalidBounds("max_value_bytes"));
    }
    if request.bounds.max_conflicts == 0 {
        issues.push(super::JoinIssue::InvalidBounds("max_conflicts"));
    }
    if !request.common_ancestor_verified {
        issues.push(super::JoinIssue::MissingBase);
    }
    if request.common_ancestor_ambiguous {
        issues.push(super::JoinIssue::AmbiguousBase);
    }
    if request.source_heads.len() < MINIMUM_SOURCE_HEADS {
        issues.push(super::JoinIssue::SourceCountInvalid);
    }
    let unique_sources = request.source_heads.iter().collect::<alloc::collections::BTreeSet<_>>();
    if unique_sources.len() != request.source_heads.len() {
        issues.push(super::JoinIssue::DuplicateSource);
    }
    let unique_roots = request.roots.iter().map(|root| root.kind).collect::<alloc::collections::BTreeSet<_>>();
    if unique_roots.len() != request.roots.len() {
        issues.push(super::JoinIssue::DuplicateRoot);
    }
    match usize::try_from(request.bounds.max_roots) {
        Ok(maximum_roots) if request.roots.len() > maximum_roots => {
            issues.push(super::JoinIssue::RootLimitExceeded);
        }
        Ok(_) => {}
        Err(_) => issues.push(super::JoinIssue::InvalidBounds("max_roots")),
    }
    debug_assert!(unique_sources.len() <= request.source_heads.len());
    debug_assert!(!issues.is_empty() || (request.common_ancestor_verified && !request.common_ancestor_ambiguous));
    issues
}

fn validate_schema_intake(_request: &super::JoinRequest, root: &super::JoinRootInput) -> Result<(), super::JoinIssue> {
    let mut schema = None;
    for value in [&root.base, &root.left, &root.right] {
        if value.root.is_none() {
            continue;
        }
        if !value.available {
            return Err(super::JoinIssue::UnavailableRoot(root.kind));
        }
        if let Some(expected) = schema {
            if value.schema_ref.as_ref() != expected {
                return Err(super::JoinIssue::MigrationRequired(root.kind));
            }
        } else {
            schema = Some(value.schema_ref.as_ref());
        }
    }
    Ok(())
}

fn add_identical(
    root: &super::JoinRootInput,
    outputs: &mut Vec<super::JoinMergedRoot>,
    conflicts: &mut Vec<super::JoinConflict>,
) {
    if root.left.root == root.right.root {
        if let Some(selected) = root.left.root.clone() {
            outputs.push(selected_output(root.kind, selected));
        }
    } else {
        conflicts.push(root_conflict(root.kind, "identical-only-mismatch"));
    }
}

fn add_ancestor_replacement(
    root: &super::JoinRootInput,
    outputs: &mut Vec<super::JoinMergedRoot>,
    conflicts: &mut Vec<super::JoinConflict>,
) {
    let selected = if root.left.root == root.base.root {
        Some(root.right.root.clone())
    } else if root.right.root == root.base.root {
        Some(root.left.root.clone())
    } else {
        None
    };
    match selected {
        Some(Some(selected)) => outputs.push(selected_output(root.kind, selected)),
        Some(None) => outputs.push(super::JoinMergedRoot {
            kind: root.kind,
            output: super::JoinOutput::Absent,
        }),
        None => conflicts.push(root_conflict(root.kind, "concurrent-root-change")),
    }
}

fn selected_output(
    kind: crate::world_commit::RootKind,
    selected: crate::world_commit::RevisionRootRef,
) -> super::JoinMergedRoot {
    super::JoinMergedRoot {
        kind,
        output: super::JoinOutput::Selected(selected),
    }
}

fn root_conflict(kind: crate::world_commit::RootKind, code: &'static str) -> super::JoinConflict {
    super::JoinConflict { kind, key: None, code }
}

pub(super) fn is_runtime_sensitive(kind: crate::world_commit::RootKind) -> bool {
    matches!(
        kind,
        crate::world_commit::RootKind::Tasks
            | crate::world_commit::RootKind::Scheduler
            | crate::world_commit::RootKind::Effects
            | crate::world_commit::RootKind::Time
            | crate::world_commit::RootKind::Entropy
            | crate::world_commit::RootKind::AuthorityObservation
            | crate::world_commit::RootKind::OpaqueMachineSnapshot
    )
}
