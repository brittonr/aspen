//! The invariants of `verification/tla/ConsensusFastPath.tla`, judged over the world after every
//! choice from the replicas' committed Raft logs and the coordinators' fast decisions.
//!
//! The chosen set is every fast decision plus every replica's committed command projection, with
//! positions counted by command sequence, so election no-ops and recovery markers occupy none.

/// One oracle a run is judged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FastPathOracle {
    /// No position holds two commands and no command holds two positions, across both paths.
    CommittedOrderAgreement,
    /// Every decision of an earlier view survives at its position in the log a marker seals.
    Recoverability,
    /// Each replica applies each session operation once, in committed order; each coordinator
    /// replies once per operation.
    AtMostOnce,
    /// No command of a view commits ahead of that view's recovery marker unless it was recovered.
    NoNewViewCommandBeforeMarker,
}

impl FastPathOracle {
    pub const ALL: [Self; 4] = [
        Self::CommittedOrderAgreement,
        Self::Recoverability,
        Self::AtMostOnce,
        Self::NoNewViewCommandBeforeMarker,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommittedOrderAgreement => "committed-order-agreement",
            Self::Recoverability => "recoverability",
            Self::AtMostOnce => "at-most-once",
            Self::NoNewViewCommandBeforeMarker => "no-new-view-command-before-marker",
        }
    }
}

/// The first failure of one oracle: the choice position it appeared at and what failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleViolation {
    pub oracle: FastPathOracle,
    pub position: u64,
    pub detail: String,
}

impl super::super::model::cluster::FastPathWorld {
    /// Every oracle failing now, with its detail.
    pub(in super::super) fn judge(&self) -> Vec<(FastPathOracle, String)> {
        [
            (FastPathOracle::CommittedOrderAgreement, self.committed_order_agreement()),
            (FastPathOracle::Recoverability, self.recoverability()),
            (FastPathOracle::AtMostOnce, self.at_most_once()),
            (FastPathOracle::NoNewViewCommandBeforeMarker, self.no_new_view_command_before_marker()),
        ]
        .into_iter()
        .filter_map(|(oracle, detail)| detail.map(|detail| (oracle, detail)))
        .collect()
    }

    // r[impl molten.consensus.fast_path_acceleration.recovery]
    fn committed_order_agreement(&self) -> Option<String> {
        let fast = self.evidence.fast_decisions.iter().map(|decision| (decision.position, decision.operation));
        let projections = self.committed_projections();
        let committed = projections
            .iter()
            .flat_map(|projection| projection.iter().enumerate().map(|(offset, operation)| (offset + 1, *operation)));
        let mut by_position = std::collections::BTreeMap::new();
        let mut by_operation = std::collections::BTreeMap::new();
        for (position, operation) in fast.chain(committed) {
            if let Some(other) = by_position.insert(position, operation).filter(|other| *other != operation) {
                return Some(format!(
                    "position {position} holds {} and {}",
                    super::super::model::names::operation_id(other),
                    super::super::model::names::operation_id(operation)
                ));
            }
            if let Some(other) = by_operation.insert(operation, position).filter(|other| *other != position) {
                return Some(format!(
                    "{} holds positions {other} and {position}",
                    super::super::model::names::operation_id(operation)
                ));
            }
        }
        None
    }

    // r[impl molten.consensus.fast_path_acceleration.recovery]
    fn recoverability(&self) -> Option<String> {
        for node in &self.nodes {
            let mut projection = Vec::with_capacity(node.raft.log.len());
            for (_, role) in self.catalog.committed(&node.raft) {
                match role {
                    super::super::model::membership::EntryRole::Command(operation) => projection.push(operation),
                    super::super::model::membership::EntryRole::Marker { view } => {
                        let lost = self.evidence.fast_decisions.iter().find(|decision| {
                            decision.view < view
                                && projection.get(decision.position.saturating_sub(1)) != Some(&decision.operation)
                        });
                        if let Some(decision) = lost {
                            return Some(format!(
                                "{}: marker of view {view} seals no {} at position {} (fast in view {})",
                                node.id,
                                super::super::model::names::operation_id(decision.operation),
                                decision.position,
                                decision.view
                            ));
                        }
                    }
                    super::super::model::membership::EntryRole::Other => {}
                }
            }
        }
        None
    }

    // r[impl molten.consensus.fast_path_acceleration.dual_path]
    fn at_most_once(&self) -> Option<String> {
        if self.evidence.duplicate_replies > 0 {
            return Some(format!("{} duplicate committed replies", self.evidence.duplicate_replies));
        }
        for node in &self.nodes {
            let mut seen = std::collections::BTreeSet::new();
            let expected: Vec<usize> = self
                .catalog
                .command_projection(&node.raft)
                .into_iter()
                .filter(|operation| seen.insert(*operation))
                .collect();
            if node.applied != expected {
                return Some(format!("{} applied {:?} for committed {:?}", node.id, node.applied, expected));
            }
        }
        None
    }

    // r[impl molten.consensus.fast_path_acceleration.recovery]
    fn no_new_view_command_before_marker(&self) -> Option<String> {
        for node in &self.nodes {
            let mut marked = std::collections::BTreeSet::new();
            let mut commands = 0_usize;
            for (entry, role) in self.catalog.committed(&node.raft) {
                match role {
                    super::super::model::membership::EntryRole::Marker { view } => {
                        marked.insert(view);
                        let sealed = self.evidence.sealed.get(&view).copied();
                        if sealed != Some(commands) {
                            return Some(format!("{}: marker of view {view} seals {sealed:?} of {commands}", node.id));
                        }
                    }
                    super::super::model::membership::EntryRole::Command(operation) => {
                        commands = commands.saturating_add(1);
                        let is_recovered =
                            self.evidence.agreed.get(&entry.term).is_some_and(|agreed| agreed.contains(&operation));
                        if !marked.contains(&entry.term) && !is_recovered {
                            return Some(format!(
                                "{}: {} of view {} commits before the view's marker",
                                node.id,
                                super::super::model::names::operation_id(operation),
                                entry.term
                            ));
                        }
                    }
                    super::super::model::membership::EntryRole::Other => {}
                }
            }
        }
        None
    }
}
