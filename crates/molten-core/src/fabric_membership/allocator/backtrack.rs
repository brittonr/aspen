use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) struct PlacementSearch<'a> {
    admitted: &'a AdmittedMembershipView,
    request: &'a PlacementRequest,
    candidates: &'a [super::pool::PlacementCandidate],
    residual: &'a mut alloc::collections::BTreeMap<String, ResourceAmount>,
    pub(super) selected: Vec<super::pool::PlacementCandidate>,
    occupied_nodes: alloc::collections::BTreeSet<String>,
    anti_values: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
    search_steps: u64,
    /// Maximum degraded replicas this pass may select.
    degraded_budget: u32,
    pub(super) selected_degraded: u32,
}

/// One level of the depth-first search: the ordinal it fills, the next candidate index it tries,
/// and the selection it applied, which is undone when the deeper level fails.
struct SearchFrame {
    ordinal: u32,
    next_index: usize,
    applied: Option<AppliedSelection>,
}

struct AppliedSelection {
    candidate_index: usize,
    prior_capacity: ResourceAmount,
    inserted_anti: Vec<(String, String)>,
}

impl<'a> PlacementSearch<'a> {
    pub(super) fn new(
        admitted: &'a AdmittedMembershipView,
        request: &'a PlacementRequest,
        candidates: &'a [super::pool::PlacementCandidate],
        residual: &'a mut alloc::collections::BTreeMap<String, ResourceAmount>,
        degraded_budget: u32,
    ) -> Self {
        let mut occupied_nodes = alloc::collections::BTreeSet::new();
        let mut anti_values: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>> =
            alloc::collections::BTreeMap::new();
        for assignment in request.current_assignments.iter().filter(|assignment| {
            assignment.active
                && assignment.service_id == request.requirements.service_id
                && assignment.role_kind == request.requirements.role_kind
        }) {
            occupied_nodes.insert(assignment.node_id.clone());
            if let Some(descriptor) = admitted.descriptors.get(&assignment.node_id) {
                for key in &request.requirements.anti_affinity_label_keys {
                    if let Some(label) = descriptor.label(key) {
                        anti_values.entry(key.clone()).or_default().insert(label.value.clone());
                    }
                }
            }
        }
        debug_assert!(occupied_nodes.len() <= request.current_assignments.len());
        debug_assert!(anti_values.len() <= request.requirements.anti_affinity_label_keys.len());
        Self {
            admitted,
            request,
            candidates,
            residual,
            selected: Vec::new(),
            occupied_nodes,
            anti_values,
            search_steps: 0,
            degraded_budget,
            selected_degraded: 0,
        }
    }

    /// Depth-first selection over an explicit stack, visiting candidates in the order a recursive
    /// search would. `Sets` resumes each deeper level at the candidate just chosen; `Orderings`
    /// restarts every deeper level at the first candidate.
    pub(super) fn search(&mut self, order: SearchOrder) -> Result<bool, Vec<MembershipIssue>> {
        let candidates = self.candidates;
        let depth = match usize::try_from(self.request.requirements.replica_count) {
            Ok(replicas) => replicas.saturating_add(1),
            Err(_) => 1,
        };
        let mut frames = Vec::with_capacity(depth);
        frames.push(SearchFrame {
            ordinal: 0,
            next_index: 0,
            applied: None,
        });
        while let Some(frame) = frames.last_mut() {
            if frame.ordinal == self.request.requirements.replica_count {
                debug_assert_eq!(u32::try_from(self.selected.len()).ok(), Some(frame.ordinal));
                return Ok(true);
            }
            if let Some(applied) = frame.applied.take() {
                self.undo(applied);
            }
            let mut deeper = None;
            while let Some(candidate) = candidates.get(frame.next_index) {
                let index = frame.next_index;
                frame.next_index = index.saturating_add(1);
                self.count_step()?;
                let Some(next_capacity) = self.selectable_capacity(candidate) else {
                    continue;
                };
                frame.applied = Some(self.apply(index, next_capacity));
                deeper = Some(SearchFrame {
                    ordinal: frame.ordinal.saturating_add(1),
                    next_index: match order {
                        SearchOrder::Sets => index,
                        #[cfg(test)]
                        SearchOrder::Orderings => 0,
                    },
                    applied: None,
                });
                break;
            }
            match deeper {
                Some(deeper) => frames.push(deeper),
                None => {
                    frames.pop();
                }
            }
        }
        debug_assert!(self.selected.is_empty());
        Ok(false)
    }

    fn count_step(&mut self) -> Result<(), Vec<MembershipIssue>> {
        self.search_steps = self
            .search_steps
            .checked_add(1)
            .ok_or_else(|| vec![MembershipIssue::ArithmeticOverflow("placement-search-steps")])?;
        if self.search_steps > MAX_PLACEMENT_SEARCH_STEPS {
            return Err(vec![MembershipIssue::SearchLimitExceeded]);
        }
        Ok(())
    }

    fn apply(&mut self, candidate_index: usize, next_capacity: ResourceAmount) -> AppliedSelection {
        let candidates = self.candidates;
        let candidate = &candidates[candidate_index];
        let prior_capacity = self.residual[&candidate.node_id];
        let inserted_anti = self.insert_anti_values(candidate);
        if let Some(capacity) = self.residual.get_mut(&candidate.node_id) {
            *capacity = next_capacity;
        }
        self.selected_degraded = self.selected_degraded.saturating_add(u32::from(candidate.degraded));
        self.selected.push(candidate.clone());
        AppliedSelection {
            candidate_index,
            prior_capacity,
            inserted_anti,
        }
    }

    fn undo(&mut self, applied: AppliedSelection) {
        let candidates = self.candidates;
        let candidate = &candidates[applied.candidate_index];
        self.selected.pop();
        self.selected_degraded = self.selected_degraded.saturating_sub(u32::from(candidate.degraded));
        if let Some(capacity) = self.residual.get_mut(&candidate.node_id) {
            *capacity = applied.prior_capacity;
        }
        self.remove_anti_values(applied.inserted_anti);
    }

    /// Every new replica needs, for each anti-affinity key, a value that no other selected replica
    /// and no active assignment of this role holds (`selectable_capacity` also requires the label).
    /// Healthy candidates supply their distinct values; degraded candidates add at most
    /// `degraded_budget` further values. This pass is satisfiable only when every key supplies at
    /// least as many such values as requested replicas.
    pub(super) fn has_anti_affinity_values(&self) -> bool {
        self.request.requirements.anti_affinity_label_keys.iter().all(|key| {
            let held = self.anti_values.get(key);
            let mut healthy: alloc::collections::BTreeSet<&str> = alloc::collections::BTreeSet::new();
            let mut degraded: alloc::collections::BTreeSet<&str> = alloc::collections::BTreeSet::new();
            for candidate in self.candidates {
                let Some(label) = self.admitted.descriptors.get(&candidate.node_id).and_then(|d| d.label(key)) else {
                    continue;
                };
                if held.is_some_and(|held| held.contains(&label.value)) {
                    continue;
                }
                if candidate.degraded {
                    degraded.insert(label.value.as_str());
                } else {
                    healthy.insert(label.value.as_str());
                }
            }
            let degraded_only = degraded.difference(&healthy).count();
            reaches_replica_count(ReplicaCountCheck {
                healthy: healthy.len(),
                degraded_only,
                budget: self.degraded_budget,
                replicas: self.request.requirements.replica_count,
            })
        })
    }

    /// The candidate's residual capacity after one more replica, when the candidate may be selected
    /// next: distinct nodes, enough capacity, the degraded budget, and a fresh value for every
    /// anti-affinity key.
    fn selectable_capacity(&self, candidate: &super::pool::PlacementCandidate) -> Option<ResourceAmount> {
        if self.request.requirements.distinct_nodes
            && (self.occupied_nodes.contains(&candidate.node_id)
                || self.selected.iter().any(|selected| selected.node_id == candidate.node_id))
        {
            return None;
        }
        let next_capacity = self.residual[&candidate.node_id].checked_sub(self.request.requirements.per_replica)?;
        if candidate.degraded && self.selected_degraded >= self.degraded_budget {
            return None;
        }
        let descriptor = &self.admitted.descriptors[&candidate.node_id];
        let is_anti_affinity_free = self.request.requirements.anti_affinity_label_keys.iter().all(|key| {
            descriptor
                .label(key)
                .is_some_and(|label| !self.anti_values.get(key).is_some_and(|values| values.contains(&label.value)))
        });
        is_anti_affinity_free.then_some(next_capacity)
    }

    fn insert_anti_values(&mut self, candidate: &super::pool::PlacementCandidate) -> Vec<(String, String)> {
        let descriptor = &self.admitted.descriptors[&candidate.node_id];
        let mut inserted = Vec::with_capacity(self.request.requirements.anti_affinity_label_keys.len());
        for key in &self.request.requirements.anti_affinity_label_keys {
            if let Some(label) = descriptor.label(key) {
                self.anti_values.entry(key.clone()).or_default().insert(label.value.clone());
                inserted.push((key.clone(), label.value.clone()));
            }
        }
        inserted
    }

    fn remove_anti_values(&mut self, inserted: Vec<(String, String)>) {
        for (key, value) in inserted {
            if let Some(values) = self.anti_values.get_mut(&key) {
                values.remove(&value);
            }
        }
    }
}

struct ReplicaCountCheck {
    healthy: usize,
    degraded_only: usize,
    budget: u32,
    replicas: u32,
}

/// Whether `healthy` distinct values plus at most `budget` of the `degraded_only` values reach
/// `replicas`. Counts are compared exactly; a count beyond `u32` always reaches it.
fn reaches_replica_count(check: ReplicaCountCheck) -> bool {
    let degraded_used = match u32::try_from(check.degraded_only) {
        Ok(count) => count.min(check.budget),
        Err(_) => check.budget,
    };
    match u32::try_from(check.healthy) {
        Ok(count) => count.saturating_add(degraded_used) >= check.replicas,
        Err(_) => true,
    }
}
