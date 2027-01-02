//! Ordered view-change recovery and the recovery-before-new-view gate.
//!
//! [`plan_recovery`] ports `Supported` and `AgreeRecoverySet` of
//! `verification/tla/ConsensusFastPath.tla` one-to-one. Every recovery quorum shares at least
//! `RecoveryThreshold = QuorumSize + SuperQuorumSize - N` replicas with every fast superquorum, so
//! each fast-committed command is held, behind its whole prefix, by that many reports. The plan
//! extends the durable base log by the maximal order that this many reports hold at every
//! position, then seals it with one marker: a recovery marker after recovered work, or an explicit
//! no-op marker when nothing is recovered. Positions count commands only; the base engine's
//! election no-ops and the markers themselves occupy no command position.
//!
//! [`RecoveryGate`] drives [`crate::succession::transition_recovery`] with that order: the base
//! engine must commit the recovered commands in order, then the marker, before the view resumes,
//! and no new-view work is admitted until it does. An agreed order carries forward when another
//! view interrupts the recovery.

mod boundary;

pub use boundary::RecoveryGate;

/// A paused replica's report of its acceptance order, sent once it joins the new base view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryReport {
    pub replica_id: alloc::string::String,
    pub base_view: u64,
    /// The replica's whole acceptance order by command position: the installed recovered prefix,
    /// then every command it accepted in its last normal view.
    pub accepted: alloc::vec::Vec<crate::quorate::OperationIdentity>,
}

/// The admitted replica set with its quorums. Derived quorums keep the recovery choice unique;
/// any other sizes are refused unless `2 * RecoveryThreshold > QuorumSize` still holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryQuorums {
    pub replicas: alloc::collections::BTreeSet<alloc::string::String>,
    pub quorums: crate::envelope::DerivedQuorums,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MarkerKind {
    /// Seals recovered commands the base engine commits before it.
    Recovery,
    /// Seals a recovery that found nothing beyond the durable base log.
    NoOp,
}

/// The original-path entry that closes recovery; new-view work waits until it commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryMarker {
    pub kind: MarkerKind,
    pub base_view: u64,
    /// Command positions the marker seals: the durable base log plus the recovered commands.
    pub sealed_commands: usize,
}

struct SealedCounts {
    base_commands: usize,
    recovered: usize,
}

impl RecoveryMarker {
    fn sealing(base_view: u64, counts: SealedCounts) -> Self {
        Self {
            kind: if counts.recovered == 0 {
                MarkerKind::NoOp
            } else {
                MarkerKind::Recovery
            },
            base_view,
            sealed_commands: counts.base_commands.saturating_add(counts.recovered),
        }
    }

    /// The marker reference committed through [`crate::succession::RecoveryAction`].
    pub fn reference(&self) -> alloc::string::String {
        let kind = match self.kind {
            MarkerKind::Recovery => "recovery-marker",
            MarkerKind::NoOp => "noop-marker",
        };
        alloc::format!("{kind}:view-{}:sealed-{}", self.base_view, self.sealed_commands)
    }
}

/// The original-path appends of a recovery, in order, and the marker that follows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryPlan {
    pub ordered: alloc::vec::Vec<crate::quorate::OperationIdentity>,
    pub marker: RecoveryMarker,
}

/// What a recovery decision is computed from: a recovery quorum's reports and the durable base log.
#[derive(Debug, Clone, Copy)]
pub struct RecoveryEvidence<'a> {
    pub reports: &'a [RecoveryReport],
    pub base_log: &'a [crate::quorate::OperationIdentity],
    pub quorums: &'a RecoveryQuorums,
}

/// `RecoveryThreshold == QuorumSize + SuperQuorumSize - N`, refused unless it selects one order.
// r[impl molten.consensus.fast_path_acceleration.recovery]
pub(crate) fn recovery_threshold(quorums: &RecoveryQuorums) -> Result<usize, crate::succession::RecoveryIssue> {
    let sizes = quorums.quorums;
    let threshold = sizes
        .majority
        .checked_add(sizes.superquorum)
        .and_then(|total| total.checked_sub(quorums.replicas.len()))
        .filter(|threshold| *threshold > 0)
        .ok_or(crate::succession::RecoveryIssue::AmbiguousRecoveryThreshold)?;
    if threshold.saturating_mul(2) <= sizes.majority {
        return Err(crate::succession::RecoveryIssue::AmbiguousRecoveryThreshold);
    }
    Ok(threshold)
}

/// Plan the ordered recovery of the base log from a recovery quorum's reports.
///
/// When more than a quorum reports, two commands can each reach the threshold at one position;
/// the specification admits either, and neither can have fast-committed, because a fast commit
/// leaves its rivals at most `N - SuperQuorumSize < RecoveryThreshold` reports. The plan then takes
/// the best-supported command, the least identity on a tie.
// r[impl molten.consensus.fast_path_acceleration.recovery]
pub fn plan_recovery(
    reports: &[RecoveryReport],
    base_log: &[crate::quorate::OperationIdentity],
    quorums: &RecoveryQuorums,
) -> Result<RecoveryPlan, crate::succession::RecoveryIssue> {
    let threshold = recovery_threshold(quorums)?;
    let base_view = reporting_view(reports, quorums)?;
    let logs: alloc::vec::Vec<&[crate::quorate::OperationIdentity]> =
        reports.iter().map(|report| report.accepted.as_slice()).collect();
    let ordered = extend_supported(&logs, base_log, threshold);
    Ok(RecoveryPlan {
        marker: RecoveryMarker::sealing(base_view, SealedCounts {
            base_commands: base_log.len(),
            recovered: ordered.len(),
        }),
        ordered,
    })
}

/// Check a claimed plan against `AgreeRecoverySet`: every position is supported, no further
/// command is, and the marker seals exactly that order in the reporting view.
// r[impl molten.consensus.fast_path_acceleration.recovery]
pub fn verify_plan(
    plan: &RecoveryPlan,
    evidence: RecoveryEvidence<'_>,
) -> Result<(), crate::succession::RecoveryIssue> {
    let threshold = recovery_threshold(evidence.quorums)?;
    let base_view = reporting_view(evidence.reports, evidence.quorums)?;
    let logs: alloc::vec::Vec<&[crate::quorate::OperationIdentity]> =
        evidence.reports.iter().map(|report| report.accepted.as_slice()).collect();
    let mut recovered = evidence.base_log.to_vec();
    for operation in &plan.ordered {
        recovered.push(operation.clone());
        let is_fresh = !recovered.split_last().is_some_and(|(last, earlier)| earlier.contains(last));
        if !is_fresh || support(&logs, &recovered) < threshold {
            return Err(crate::succession::RecoveryIssue::RecoveryOrderUnsupported);
        }
    }
    if next_supported(&logs, &recovered, threshold).is_some() {
        return Err(crate::succession::RecoveryIssue::RecoveryIncomplete);
    }
    if plan.marker
        != RecoveryMarker::sealing(base_view, SealedCounts {
            base_commands: evidence.base_log.len(),
            recovered: plan.ordered.len(),
        })
    {
        return Err(crate::succession::RecoveryIssue::MarkerMismatch);
    }
    debug_assert_eq!(recovered.len(), evidence.base_log.len().saturating_add(plan.ordered.len()));
    debug_assert_eq!(plan.marker.base_view, base_view);
    Ok(())
}

/// Distinct admitted reporters, at least a quorum, all in one base view.
fn reporting_view(
    reports: &[RecoveryReport],
    quorums: &RecoveryQuorums,
) -> Result<u64, crate::succession::RecoveryIssue> {
    let mut reporters = alloc::collections::BTreeSet::new();
    for report in reports {
        if !quorums.replicas.contains(&report.replica_id) {
            return Err(crate::succession::RecoveryIssue::UnknownRecoveryReporter);
        }
        if !reporters.insert(report.replica_id.as_str()) {
            return Err(crate::succession::RecoveryIssue::DuplicateRecoveryReport);
        }
    }
    if reporters.len() < quorums.quorums.majority {
        return Err(crate::succession::RecoveryIssue::InsufficientRecoveryReports);
    }
    let mut views = reports.iter().map(|report| report.base_view);
    let view = views.next().ok_or(crate::succession::RecoveryIssue::InsufficientRecoveryReports)?;
    if views.any(|other| other != view) {
        return Err(crate::succession::RecoveryIssue::ViewMismatch);
    }
    debug_assert!(reporters.len() >= quorums.quorums.majority);
    debug_assert_eq!(reporters.len(), reports.len());
    Ok(view)
}

/// The maximal extension of `base` that `threshold` logs hold at every position.
pub(crate) fn extend_supported<T: Ord + Clone>(logs: &[&[T]], base: &[T], threshold: usize) -> alloc::vec::Vec<T> {
    let mut recovered = base.to_vec();
    while let Some(next) = next_supported(logs, &recovered, threshold) {
        recovered.push(next);
    }
    recovered.split_off(base.len())
}

/// Logs holding `prefix` as a prefix: `Cardinality({r \in Q : IsPrefix(prefix, rlog[r])})`.
fn support<T: Eq>(logs: &[&[T]], prefix: &[T]) -> usize {
    logs.iter().filter(|log| log.starts_with(prefix)).count()
}

/// The command not yet in `recovered` that the most logs hold right after it, if at least
/// `threshold` do; the least such command on a tie.
fn next_supported<T: Ord + Clone>(logs: &[&[T]], recovered: &[T], threshold: usize) -> Option<T> {
    let mut counts: alloc::collections::BTreeMap<&T, usize> = alloc::collections::BTreeMap::new();
    let followers = logs.iter().filter(|log| log.starts_with(recovered)).filter_map(|log| log.get(recovered.len()));
    for follower in followers {
        let count = counts.entry(follower).or_insert(0);
        *count = count.saturating_add(1);
    }
    counts
        .into_iter()
        .filter(|(command, count)| *count >= threshold && !recovered.contains(command))
        .max_by(|(left, left_count), (right, right_count)| left_count.cmp(right_count).then_with(|| right.cmp(left)))
        .map(|(command, _)| command.clone())
}
