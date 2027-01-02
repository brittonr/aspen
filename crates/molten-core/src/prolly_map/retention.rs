use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.prolly_map.retention]
pub fn plan_gc(
    profile: &MerkleSpec,
    all_nodes: &[PageRef],
    roots: &[PageRef],
    pins: &[PageRef],
    facts: &[GraphFact],
) -> Result<GcPlan, Vec<MerkleError>> {
    if length_exceeds(facts.len(), profile.limits.max_graph_facts)
        || length_exceeds(all_nodes.len(), profile.limits.max_graph_facts)
    {
        return Err(vec![MerkleError::GraphLimitExceeded]);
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
    let mut pending = roots.iter().chain(pins).map(PageRef::as_str).collect::<Vec<_>>();
    let max_diagnostics = all_nodes.len().saturating_add(roots.len()).saturating_add(pins.len());
    let mut diagnostics = Vec::with_capacity(max_diagnostics);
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
        pending.extend(fact.children.iter().map(PageRef::as_str));
    }
    diagnostics.sort();
    diagnostics.dedup();
    let all = all_nodes.iter().map(PageRef::as_str).collect::<alloc::collections::BTreeSet<_>>();
    let candidate_unreachable =
        all.difference(&reachable).map(|value| PageRef::new((*value).to_string())).collect::<Vec<_>>();
    debug_assert!(is_complete || !diagnostics.is_empty());
    debug_assert!(candidate_unreachable.len() <= all_nodes.len());
    Ok(GcPlan {
        profile_ref: profile.profile_ref.clone(),
        roots: sorted_refs(roots),
        pins: sorted_refs(pins),
        reachable: reachable.into_iter().map(|value| PageRef::new(value.to_string())).collect(),
        candidate_unreachable,
        complete: is_complete,
        deletion_authorized: false,
        diagnostics,
    })
}

pub fn facts_from_snapshot(profile: &MerkleSpec, snapshot: &IndexSnapshot) -> Result<Vec<GraphFact>, Vec<MerkleError>> {
    validate_snapshot(profile, snapshot).map(|read| read.graph_facts)
}

fn duplicate_graph_fact_issue(node_ref: &str) -> MerkleError {
    MerkleError::DuplicateGraphFact(node_ref.to_string())
}

fn validate_refs(all_nodes: &[PageRef], roots: &[PageRef], pins: &[PageRef]) -> Vec<MerkleError> {
    all_nodes
        .iter()
        .chain(roots)
        .chain(pins)
        .filter(|node_ref| !is_content_ref(node_ref.as_str()))
        .map(|node_ref| MerkleError::MalformedReference(node_ref.as_str().to_string()))
        .collect()
}

fn sorted_refs(values: &[PageRef]) -> Vec<PageRef> {
    let mut values = values.to_vec();
    values.sort();
    values.dedup();
    values
}

fn length_exceeds(count: usize, maximum: u32) -> bool {
    match u32::try_from(count) {
        Ok(value) => value > maximum,
        Err(_) => true,
    }
}
