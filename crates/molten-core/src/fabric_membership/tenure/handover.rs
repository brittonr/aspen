use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentAuthoritySnapshot {
    pub fencing_profile: FencingProfile,
    pub enforced_assignment_epoch: u64,
    pub enforced_fencing_token: u64,
    pub required_enforcement: FencingEnforcement,
}

/// A caller's request to pass a `Quarantined` role slot to a fenced successor.
///
/// The clearance only names what it relies on; it is not evidence and it does not
/// choose the fence strength. Succession is admitted against the reconciliation
/// record the assignment owner persisted for the exact quarantined assignment and
/// against a fence observed independently from the fencing authority, at the
/// strength `minimum_quarantine_succession_enforcement` derives from the nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineClearance {
    pub quarantined_assignment_ref: String,
    pub reconciliation_ref: String,
}

/// What a quarantine reconciliation record is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum QuarantineReconciliationBasis {
    /// A committed quarantine transition; the evidence is its observed role effect.
    CommittedEffect { intent_ref: String },
    /// An uncertain pending intent quarantined under authority; the evidence is the authorization.
    ReconciledIntent { intent_ref: String },
    /// A quarantine committed before reconciliation records existed, bound to its quarantine
    /// transition ref; the evidence is the authorization.
    LegacyRecord { transition_ref: String },
}

impl QuarantineReconciliationBasis {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::CommittedEffect { .. } => "committed-effect",
            Self::ReconciledIntent { .. } => "reconciled-intent",
            Self::LegacyRecord { .. } => "legacy-record",
        }
    }

    pub fn bound_ref(&self) -> &str {
        match self {
            Self::CommittedEffect { intent_ref } | Self::ReconciledIntent { intent_ref } => intent_ref,
            Self::LegacyRecord { transition_ref } => transition_ref,
        }
    }
}

/// Reconciliation record persisted by the assignment owner when an assignment
/// entered `Quarantined`. `reconcile_ref` is the owner-computed canonical
/// identity of the other fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineReconciliation {
    pub assignment_id: String,
    pub quarantined_assignment_ref: String,
    pub basis: QuarantineReconciliationBasis,
    pub evidence_ref: String,
    pub reconcile_ref: String,
}

/// A fence observed from the fencing authority, independently of any caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FenceObservation {
    pub fencing_profile: FencingProfile,
    pub enforced_assignment_epoch: u64,
    pub enforced_fencing_token: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencedOperation {
    pub assignment_id: String,
    pub service_generation: u64,
    pub assignment_epoch: u64,
    pub fencing_token: u64,
    pub fencing_profile_ref: String,
    pub authority_ref: String,
    pub required_enforcement: FencingEnforcement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrainProgress {
    pub assignment_id: String,
    pub assignment_epoch: u64,
    pub new_work_stopped: bool,
    pub handoff_required: bool,
    pub handoff_complete: bool,
    pub checkpoint_ref: Option<String>,
    pub role_stopped: bool,
    pub release_acknowledged: bool,
    pub grace_deadline_ticks: u64,
    pub now_ticks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DrainDecision {
    Continue,
    ReadyToRelease,
    ForceReleaseUncertain,
}

impl DrainDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Continue => "continue",
            Self::ReadyToRelease => "ready-to-release",
            Self::ForceReleaseUncertain => "force-release-uncertain",
        }
    }
}
