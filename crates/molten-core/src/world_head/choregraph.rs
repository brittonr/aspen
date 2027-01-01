#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const WORLD_HISTORY_SCHEMA_DOMAIN: &[u8] = b"molten.world-head.choregraph-schema.v1";
const WORLD_HISTORY_SCHEMA_LABEL: &[u8] = b"molten-world-commit-v1";
const WORLD_PARENT_ROLE: &str = "world-parent";
const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_DIGEST_BYTES: usize = 32;
const HEX_PAIR_WIDTH: usize = 2;
const ISSUES_PER_HISTORY_NODE: usize = 3;

pub(crate) trait HistoryGraphPort {
    fn new_graph(
        &self,
        limits: choregraph_history::model::Limits,
    ) -> Result<choregraph_history::dag::Graph, choregraph_history::model::Error>;
}

pub(crate) struct ChoregraphWorldHistory {
    pub graph: choregraph_history::dag::Graph,
    pub events:
        alloc::collections::BTreeMap<crate::world_commit::WorldCommitRef, choregraph_history::identity::EventId>,
}

pub(crate) fn build_choregraph_history(
    nodes: &[super::WorldCommitHistoryNode],
    policy_ref: &super::WorldHeadPolicyRef,
    bounds: &super::WorldHeadBounds,
    graph_port: &impl HistoryGraphPort,
) -> Result<ChoregraphWorldHistory, Vec<super::WorldHeadIssue>> {
    let mut issues = validate_history_shape(nodes, bounds);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }

    let limits = history_limits(bounds).map_err(|issue| vec![issue])?;
    let mut graph = graph_port.new_graph(limits).map_err(|_| {
        vec![super::WorldHeadIssue::InvalidBounds(
            super::WorldHeadBound::ChoregraphLimits,
        )]
    })?;
    let mut events = alloc::collections::BTreeMap::new();
    debug_assert!(events.len() <= bounds.max_history_nodes);
    let mut pending = nodes.to_vec();
    pending.sort_by(|left, right| left.commit.cmp(&right.commit));
    let schema_identity =
        choregraph_history::identity::Digest::derive(WORLD_HISTORY_SCHEMA_DOMAIN, WORLD_HISTORY_SCHEMA_LABEL);
    let policy_identity = digest_from_reference(policy_ref.as_str()).map_err(|issue| vec![issue])?;

    let mut next_pending = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let mut admitted_count = 0_usize;
        for node in pending.drain(..) {
            if !node.parents.iter().all(|parent| events.contains_key(parent)) {
                next_pending.push(node);
                continue;
            }
            let draft =
                build_event_draft(&node, &events, schema_identity, policy_identity).map_err(|issue| vec![issue])?;
            let admission = graph.admit(draft).map_err(|_| vec![super::WorldHeadIssue::ChoregraphDenied])?;
            if events.len() >= bounds.max_history_nodes {
                return Err(vec![super::WorldHeadIssue::HistoryLimitExceeded]);
            }
            events.insert(node.commit, admission.event);
            graph = admission.graph;
            admitted_count = admitted_count.saturating_add(1);
        }
        if admitted_count == 0 {
            return Err(vec![super::WorldHeadIssue::HistoryCycle]);
        }
        core::mem::swap(&mut pending, &mut next_pending);
    }

    Ok(ChoregraphWorldHistory { graph, events })
}

fn build_event_draft(
    node: &super::WorldCommitHistoryNode,
    events: &alloc::collections::BTreeMap<crate::world_commit::WorldCommitRef, choregraph_history::identity::EventId>,
    schema_identity: choregraph_history::identity::Digest,
    policy_identity: choregraph_history::identity::Digest,
) -> Result<choregraph_history::model::EventDraft, super::WorldHeadIssue> {
    let payload_identity = digest_from_reference(node.commit.as_str())?;
    let mut parents = node
        .parents
        .iter()
        .map(|parent| choregraph_history::model::ParentLink {
            role: WORLD_PARENT_ROLE.to_string(),
            event: events[parent],
        })
        .collect::<Vec<_>>();
    parents.sort();
    let is_merge = parents.len() > 1;
    Ok(choregraph_history::model::EventDraft {
        version: choregraph_history::model::HISTORY_EVENT_VERSION_V1,
        class: if is_merge {
            choregraph_history::model::EventClass::Merge
        } else {
            choregraph_history::model::EventClass::Application
        },
        payload_identity,
        parents,
        schema_identity,
        projection_identity: is_merge.then_some(policy_identity),
        metadata: Vec::new(),
    })
}

fn validate_history_shape(
    nodes: &[super::WorldCommitHistoryNode],
    bounds: &super::WorldHeadBounds,
) -> Vec<super::WorldHeadIssue> {
    let issue_capacity = nodes.len().saturating_mul(ISSUES_PER_HISTORY_NODE);
    let mut issues = Vec::with_capacity(issue_capacity);
    if nodes.is_empty() {
        issues.push(super::WorldHeadIssue::HistoryEmpty);
        return issues;
    }
    if nodes.len() > bounds.max_history_nodes {
        issues.push(super::WorldHeadIssue::HistoryLimitExceeded);
    }
    let known = nodes.iter().map(|node| node.commit.clone()).collect::<alloc::collections::BTreeSet<_>>();
    if known.len() != nodes.len() {
        issues.push(super::WorldHeadIssue::DuplicateHistoryNode);
    }
    for node in nodes {
        if node.parents.len() > bounds.max_parents_per_commit {
            issues.push(super::WorldHeadIssue::ParentLimitExceeded);
        }
        let unique = node.parents.iter().collect::<alloc::collections::BTreeSet<_>>();
        if unique.len() != node.parents.len() {
            issues.push(super::WorldHeadIssue::DuplicateHistoryNode);
        }
        if node.parents.iter().any(|parent| !known.contains(parent)) {
            issues.push(super::WorldHeadIssue::MissingHistoryParent);
        }
        if node.parents.contains(&node.commit) {
            issues.push(super::WorldHeadIssue::HistoryCycle);
        }
    }
    issues
}

fn history_limits(bounds: &super::WorldHeadBounds) -> Result<choregraph_history::model::Limits, super::WorldHeadIssue> {
    let max_events = u32::try_from(bounds.max_history_nodes)
        .map_err(|_| super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxHistoryNodes))?;
    let max_parents = u32::try_from(bounds.max_parents_per_commit)
        .map_err(|_| super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxParentsPerCommit))?;
    let max_metadata = u32::try_from(super::MAX_WORLD_HEAD_METADATA_ENTRIES)
        .map_err(|_| super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxMetadataEntries))?;
    let max_label_bytes = u32::try_from(super::MAX_WORLD_HEAD_LABEL_BYTES)
        .map_err(|_| super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxLabelBytes))?;
    Ok(choregraph_history::model::Limits {
        max_events,
        max_parents,
        max_metadata_entries: max_metadata,
        max_label_bytes,
        max_projection_events: max_events,
    })
}

pub(crate) fn digest_from_reference(
    reference: &str,
) -> Result<choregraph_history::identity::Digest, super::WorldHeadIssue> {
    let digest = reference.strip_prefix(BLAKE3_PREFIX).ok_or(super::WorldHeadIssue::ChoregraphDenied)?;
    if digest.len() != BLAKE3_DIGEST_BYTES.saturating_mul(HEX_PAIR_WIDTH)
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(super::WorldHeadIssue::ChoregraphDenied);
    }
    let mut bytes = [0_u8; BLAKE3_DIGEST_BYTES];
    for (index, output) in bytes.iter_mut().enumerate() {
        let start = index.saturating_mul(HEX_PAIR_WIDTH);
        let end = start.saturating_add(HEX_PAIR_WIDTH);
        let pair = digest.get(start..end).ok_or(super::WorldHeadIssue::ChoregraphDenied)?;
        *output = u8::from_str_radix(pair, 16).map_err(|_| super::WorldHeadIssue::ChoregraphDenied)?;
    }
    Ok(choregraph_history::identity::Digest::from_bytes(bytes))
}
