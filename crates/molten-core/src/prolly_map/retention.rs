use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.prolly_map.retention]
pub fn plan_gc(
    profile: &ProllyProfile,
    all_nodes: &[NodeRef],
    roots: &[NodeRef],
    pins: &[NodeRef],
    facts: &[GraphFact],
) -> Result<GcPlan, Vec<ProllyIssue>> {
    if length_exceeds(facts.len(), profile.limits.max_graph_facts)
        || length_exceeds(all_nodes.len(), profile.limits.max_graph_facts)
    {
        return Err(vec![ProllyIssue::GraphLimitExceeded]);
    }
    let mut issues = validate_refs(all_nodes, roots, pins);
    let mut index = alloc::collections::BTreeMap::<&str, &GraphFact>::new();
    for fact in facts {
        if index.insert(fact.node_ref.as_str(), fact).is_some() {
            issues.push(duplicate_graph_fact_issue(fact.node_ref.as_str()));
        }
    }
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let mut reachable = alloc::collections::BTreeSet::<&str>::new();
    let mut pending = roots.iter().chain(pins).map(NodeRef::as_str).collect::<Vec<_>>();
    let diagnostic_capacity = all_nodes.len().saturating_add(roots.len()).saturating_add(pins.len());
    let mut diagnostics = Vec::with_capacity(diagnostic_capacity);
    let mut is_complete = true;
    while let Some(node_ref) = pending.pop() {
        if !reachable.insert(node_ref) {
            continue;
        }
        let Some(fact) = index.get(node_ref) else {
            is_complete = false;
            diagnostics.push(format!("missing-graph-fact:{node_ref}"));
            continue;
        };
        if !fact.complete {
            is_complete = false;
            diagnostics.push(format!("incomplete-graph-fact:{node_ref}"));
        }
        pending.extend(fact.children.iter().map(NodeRef::as_str));
    }
    diagnostics.sort();
    diagnostics.dedup();
    let all = all_nodes.iter().map(NodeRef::as_str).collect::<alloc::collections::BTreeSet<_>>();
    let candidate_unreachable =
        all.difference(&reachable).map(|value| NodeRef::new((*value).to_string())).collect::<Vec<_>>();
    Ok(GcPlan {
        profile_ref: profile.profile_ref.clone(),
        roots: sorted_refs(roots),
        pins: sorted_refs(pins),
        reachable: reachable.into_iter().map(|value| NodeRef::new(value.to_string())).collect(),
        candidate_unreachable,
        complete: is_complete,
        deletion_authorized: false,
        diagnostics,
    })
}

pub fn facts_from_snapshot(
    profile: &ProllyProfile,
    snapshot: &MapSnapshot,
) -> Result<Vec<GraphFact>, Vec<ProllyIssue>> {
    validate_snapshot(profile, snapshot).map(|read| read.graph_facts)
}

fn duplicate_graph_fact_issue(node_ref: &str) -> ProllyIssue {
    ProllyIssue::DuplicateGraphFact(node_ref.to_string())
}

fn validate_refs(all_nodes: &[NodeRef], roots: &[NodeRef], pins: &[NodeRef]) -> Vec<ProllyIssue> {
    all_nodes
        .iter()
        .chain(roots)
        .chain(pins)
        .filter(|node_ref| !is_content_ref(node_ref.as_str()))
        .map(|node_ref| ProllyIssue::MalformedReference(node_ref.as_str().to_string()))
        .collect()
}

fn sorted_refs(values: &[NodeRef]) -> Vec<NodeRef> {
    let mut values = values.to_vec();
    values.sort();
    values.dedup();
    values
}

fn length_exceeds(length: usize, maximum: u32) -> bool {
    match u32::try_from(length) {
        Ok(length) => length > maximum,
        Err(_) => true,
    }
}
