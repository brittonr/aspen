//! Reachability and cycle walks over an observed world-commit parent graph.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const WALK_EVENT_FACTOR: usize = 2;

pub(super) fn unreachable_observations<'a>(
    root: &super::super::WorldCommitRef,
    graph: &'a alloc::collections::BTreeMap<super::super::WorldCommitRef, Vec<super::super::WorldCommitRef>>,
) -> Vec<&'a super::super::WorldCommitRef> {
    let mut reachable = alloc::collections::BTreeSet::new();
    let mut stack = Vec::with_capacity(graph.len());
    stack.push(root);
    while let Some(node) = stack.pop() {
        if !reachable.insert(node) {
            continue;
        }
        if let Some(parents) = graph.get(node) {
            stack.extend(parents.iter().filter(|parent| !reachable.contains(parent)));
        }
    }
    graph.keys().filter(|commit_ref| !reachable.contains(commit_ref)).collect()
}

pub(super) fn first_cycle(
    root: &super::super::WorldCommitRef,
    graph: &alloc::collections::BTreeMap<super::super::WorldCommitRef, Vec<super::super::WorldCommitRef>>,
) -> Option<super::super::WorldCommitRef> {
    let max_events = graph.len().saturating_mul(WALK_EVENT_FACTOR);
    let mut stack = Vec::with_capacity(max_events);
    let mut visiting = alloc::collections::BTreeSet::new();
    let mut visited = alloc::collections::BTreeSet::new();
    for start in core::iter::once(root).chain(graph.keys()) {
        if visited.contains(start) {
            continue;
        }
        stack.push((start.clone(), false));
        while let Some((node, is_exit)) = stack.pop() {
            if is_exit {
                visiting.remove(&node);
                visited.insert(node);
                continue;
            }
            if visited.contains(&node) {
                continue;
            }
            if !visiting.insert(node.clone()) {
                return Some(node);
            }
            stack.push((node.clone(), true));
            if let Some(parents) = graph.get(&node) {
                for parent in parents.iter().rev() {
                    stack.push((parent.clone(), false));
                }
            }
        }
    }
    debug_assert!(visiting.is_empty());
    debug_assert!(visited.contains(root));
    None
}
