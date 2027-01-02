//! The invariants of `verification/tla/ConsensusFastPath.tla`, judged over the world after every
//! choice from the replicas' committed Raft logs and the coordinators' fast decisions.
//!
//! The chosen set is every fast decision plus every replica's committed command projection, with
//! positions counted by command sequence, so election no-ops and recovery markers occupy none.

/// One oracle a run is judged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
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

/// Every oracle failing now, with its detail.
pub(in super::super) fn judge(world: &super::super::model::cluster::FastPathWorld) -> Vec<(FastPathOracle, String)> {
    [
        (FastPathOracle::CommittedOrderAgreement, committed_order_agreement(world)),
        (FastPathOracle::Recoverability, recoverability(world)),
        (FastPathOracle::AtMostOnce, at_most_once(world)),
        (FastPathOracle::NoNewViewCommandBeforeMarker, no_new_view_command_before_marker(world)),
    ]
    .into_iter()
    .filter_map(|(oracle, detail)| detail.map(|detail| (oracle, detail)))
    .collect()
}

// r[impl molten.consensus.fast_path_acceleration.recovery]
fn committed_order_agreement(world: &super::super::model::cluster::FastPathWorld) -> Option<String> {
    let fast = world.evidence.fast_decisions.iter().map(|decision| (decision.position, decision.operation));
    let projections = world.committed_projections();
    let committed = projections.iter().flat_map(|projection| {
        projection.iter().enumerate().map(|(offset, operation)| (offset.saturating_add(1), *operation))
    });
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
    debug_assert_eq!(by_position.len(), by_operation.len());
    debug_assert_eq!(projections.len(), world.nodes.len());
    None
}

// r[impl molten.consensus.fast_path_acceleration.recovery]
fn recoverability(world: &super::super::model::cluster::FastPathWorld) -> Option<String> {
    let max_entries = world.nodes.iter().map(|node| node.raft.log.len()).max().unwrap_or(0);
    let mut projection = Vec::with_capacity(max_entries);
    for node in &world.nodes {
        projection.clear();
        for (_, role) in world.catalog.committed(&node.raft) {
            match role {
                super::super::model::membership::EntryRole::Command(operation) => projection.push(operation),
                super::super::model::membership::EntryRole::Marker { view } => {
                    let lost = world.evidence.fast_decisions.iter().find(|decision| {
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
    debug_assert!(projection.len() <= max_entries);
    debug_assert!(!world.nodes.is_empty());
    None
}

// r[impl molten.consensus.fast_path_acceleration.dual_path]
fn at_most_once(world: &super::super::model::cluster::FastPathWorld) -> Option<String> {
    if world.evidence.duplicate_replies > 0 {
        return Some(format!("{} duplicate committed replies", world.evidence.duplicate_replies));
    }
    for node in &world.nodes {
        let mut seen = std::collections::BTreeSet::new();
        let expected: Vec<usize> = world
            .catalog
            .command_projection(&node.raft)
            .into_iter()
            .filter(|operation| seen.insert(*operation))
            .collect();
        if node.applied != expected {
            return Some(format!("{} applied {:?} for committed {:?}", node.id, node.applied, expected));
        }
    }
    debug_assert!(!world.nodes.is_empty());
    debug_assert!(world.quorums.majority > 0);
    None
}

// r[impl molten.consensus.fast_path_acceleration.recovery]
fn no_new_view_command_before_marker(world: &super::super::model::cluster::FastPathWorld) -> Option<String> {
    for node in &world.nodes {
        let mut marked = std::collections::BTreeSet::new();
        let mut commands = 0_usize;
        for (entry, role) in world.catalog.committed(&node.raft) {
            match role {
                super::super::model::membership::EntryRole::Marker { view } => {
                    marked.insert(view);
                    let sealed = world.evidence.sealed.get(&view).copied();
                    if sealed != Some(commands) {
                        return Some(format!("{}: marker of view {view} seals {sealed:?} of {commands}", node.id));
                    }
                }
                super::super::model::membership::EntryRole::Command(operation) => {
                    commands = commands.saturating_add(1);
                    let is_recovered =
                        world.evidence.agreed.get(&entry.term).is_some_and(|agreed| agreed.contains(&operation));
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
    debug_assert!(!world.nodes.is_empty());
    debug_assert!(world.quorums.majority > 0);
    None
}
