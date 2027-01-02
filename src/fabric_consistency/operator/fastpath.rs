//! The operator surface of the default-off consensus fast path: a status readback and the
//! enable and disable workflows.
//!
//! [`fast_path_status`] is the one mapping from the shell's `FastPathReadback` to the
//! operator's [`FastPathStatus`]. It reports base-path and fast-path health separately, the
//! three-replica limit, the routing decision, the recovery phase, resource use, the evidence
//! ledger, and the non-claims. Its `production_admitted` is false and bound to the live Raft
//! production denial receipt through `is_production_denial`: a snapshot that claims production,
//! or a status bound to any other receipt, is refused. Nothing here admits production or claims
//! a benefit.

mod toggle;

#[cfg(test)]
mod tests;

pub use toggle::*;

type Snapshot = crate::fabric_consistency::fastpath::shell::FastPathReadback;
type Availability = molten_fastpath_core::acceleration::compose::PathAvailability;
type Route = molten_fastpath_core::acceleration::helm::RouteDecision;

/// The health of one path as the fast-path shell observes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathHealth {
    Available,
    Unavailable,
    /// The fast path stopped routing new attempts: a node fault or a broken order promise.
    Faulted,
    /// The shell observes no replicas for this path; the base readback reports base health.
    Unobserved,
}

impl PathHealth {
    const fn of(is_available: bool) -> Self {
        if is_available {
            Self::Available
        } else {
            Self::Unavailable
        }
    }
}

/// Resource use against the descriptor's envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FastPathResourceUse {
    pub envelope: molten_fastpath_core::acceleration::blueprint::ResourceEnvelope,
    pub inflight_attempts: usize,
    pub peak_inflight_attempts: u32,
    pub send_failures: u64,
}

/// The operator readback of one fast-path service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathStatus {
    pub node_id: String,
    pub selection: molten_fastpath_core::envelope::SelectionMode,
    pub admission: molten_fastpath_core::acceleration::ledger::AdmissionOutcome,
    pub issues: Vec<molten_fastpath_core::acceleration::compose::CompatibilityIssue>,
    pub is_active: bool,
    pub inactive_reason: Option<crate::fabric_consistency::fastpath::shell::InactiveReason>,
    pub base_term: u64,
    pub acceleration_view: u64,
    pub is_leading: bool,
    pub base_health: PathHealth,
    pub fast_health: PathHealth,
    pub path_availability: Option<Availability>,
    /// The three-replica limit (`DerivedQuorums::fast_path_requires_every_replica`): losing any
    /// replica loses the fast path while the base majority stays available.
    pub is_every_replica_required: bool,
    /// The node's last routing decision; none while inactive or before the first routed attempt.
    pub route: Option<Route>,
    pub recovery_phase: Option<molten_fastpath_core::succession::RecoveryPhase>,
    pub resources: FastPathResourceUse,
    pub counters: crate::fabric_consistency::fastpath::shell::FastPathCounters,
    pub fault: Option<crate::fabric_consistency::fastpath::shell::FastPathFault>,
    pub is_order_promise_broken: bool,
    /// The fast-path evidence ledger's ref and record count.
    pub evidence_ref: String,
    pub evidence_records: usize,
    /// Always false, and bound to `production_admission_ref`.
    pub production_admitted: bool,
    /// The live Raft production denial receipt the status is bound to.
    pub production_admission_ref: String,
    pub non_claims: Vec<String>,
}

/// The operator status of `snapshot`, whose `route` is the node's last routing decision, bound to
/// the production denial receipt `production_admission_ref`
/// (`raft::production_admission_decision().receipt_ref`).
// r[impl molten.consensus.fast_path_acceleration.evidence]
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub fn fast_path_status(
    snapshot: &Snapshot,
    production_admission_ref: &str,
) -> crate::failures::Result<FastPathStatus> {
    validate_snapshot(snapshot, production_admission_ref)?;
    debug_assert!(!snapshot.node_id.is_empty());
    debug_assert!(!production_admission_ref.is_empty());
    Ok(FastPathStatus {
        node_id: snapshot.node_id.clone(),
        selection: snapshot.selection,
        admission: snapshot.admission,
        issues: snapshot.issues.clone(),
        is_active: snapshot.is_active,
        inactive_reason: snapshot.inactive_reason,
        base_term: snapshot.base_term,
        acceleration_view: snapshot.acceleration_view,
        is_leading: snapshot.is_leading,
        base_health: snapshot.availability.map_or(PathHealth::Unobserved, |paths| PathHealth::of(paths.base_available)),
        fast_health: fast_health(snapshot),
        path_availability: snapshot.availability,
        is_every_replica_required: snapshot.is_every_replica_required,
        route: snapshot.route,
        recovery_phase: snapshot.recovery_phase.clone(),
        resources: FastPathResourceUse {
            envelope: snapshot.resources,
            inflight_attempts: snapshot.inflight_attempts,
            peak_inflight_attempts: snapshot.peak_inflight_attempts,
            send_failures: snapshot.send_failures,
        },
        counters: snapshot.counters,
        fault: snapshot.fault.clone(),
        is_order_promise_broken: snapshot.is_order_promise_broken,
        evidence_ref: snapshot.evidence_ref.clone(),
        evidence_records: snapshot.evidence_records,
        production_admitted: snapshot.is_production_admitted,
        production_admission_ref: production_admission_ref.to_owned(),
        non_claims: snapshot.non_claims.iter().cloned().collect(),
    })
}

/// Refuse a status that is not exactly the bound production denial.
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub fn verify_fast_path_status(status: &FastPathStatus) -> crate::failures::Result<()> {
    verify_production_denial(status.production_admitted, &status.production_admission_ref)
}

fn verify_production_denial(admitted: bool, decision_ref: &str) -> crate::failures::Result<()> {
    if crate::fabric_consistency::raft::is_production_denial(
        crate::fabric_consistency::raft::ProductionClaim::from(admitted),
        decision_ref,
    )? {
        return Ok(());
    }
    Err(crate::failures::Failure::invalid_harness(
        "fast-path status is not bound to the live Raft production denial receipt",
    ))
}

fn validate_snapshot(snapshot: &Snapshot, production_admission_ref: &str) -> crate::failures::Result<()> {
    verify_production_denial(snapshot.is_production_admitted, production_admission_ref)?;
    let is_missing_non_claim = molten_fastpath_core::acceleration::blueprint::required_non_claims()
        .iter()
        .any(|claim| !snapshot.non_claims.contains(*claim));
    if is_missing_non_claim {
        return Err(crate::failures::Failure::invalid_harness("fast-path status lacks a required non-claim"));
    }
    if snapshot.route.is_some() && !snapshot.is_active {
        return Err(crate::failures::Failure::invalid_harness("an inactive fast path reports a routing decision"));
    }
    crate::codec::validate_content_ref(&snapshot.evidence_ref)
}

fn fast_health(snapshot: &Snapshot) -> PathHealth {
    if !snapshot.is_active {
        return PathHealth::Unavailable;
    }
    if snapshot.fault.is_some() || snapshot.is_order_promise_broken {
        return PathHealth::Faulted;
    }
    snapshot.availability.map_or(PathHealth::Unobserved, |paths| PathHealth::of(paths.fast_available))
}
