#![feature(register_tool)]
#![register_tool(octet)]
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

//! Pure bounded design model of Aspen's blocked consensus fast-path acceleration, and the pure
//! descriptor, compatibility, conflict-contract, and dual-path identity kernels of its
//! default-off, production-denied acceleration profile.
//!
//! The crate owns the model profile admission and derived quorums, the conflict contract,
//! stable-view fast admission with its proposer-promise and proposer-acknowledgement guards,
//! the view-change recovery transitions, the session-keyed application ledger, the bounded
//! fault corpus, and the model-only evidence vocabulary. Its `acceleration` module owns typed
//! acceleration descriptors (`blueprint`), composite admission against the running base engine
//! (`compose`), the extension-owned conflict-classifier contract (`charter`), dual-path identity
//! binding and normalized outcomes (`tether`), bounded canonical evidence (`ledger`), the base
//! production-admission input port (`warrant`), the replica's durable fast acceptance log
//! (`accept`), the coordinator's fast-attempt collector (`muster`), ordered view-change recovery
//! with its recovery-before-new-view gate (`recover`), and adaptive routing over a typed profile
//! and bounded telemetry (`helm`). It has no filesystem, process, network, clock, Tokio, Iroh,
//! Redb, Wasmtime, or Preserves
//! dependency. The `molten` shell (`src/fabric_consistency/fastpath/`) re-exports the model at
//! the historical facade path and maps each typed [`Rejection`] into a classified `Failure`.
// r[impl molten.consensus.no_std_raft_and_reliability_kernels]
// r[impl molten.project.tier1_no_std_kernel_crates]

extern crate alloc;

pub mod acceleration;
pub mod commute;
pub mod envelope;
pub mod hazard;
pub mod quorate;
pub mod succession;
pub mod witness;

#[cfg(test)]
mod tests;

/// Expands its items only where the experimental loopback harness selection of operator decision
/// D1 exists, under this crate's `test-fixtures` feature, so a dependent can name
/// `SelectionMode::ExperimentalLoopbackHarness` without assuming how its own features unify.
#[cfg(feature = "test-fixtures")]
#[macro_export]
macro_rules! with_loopback_harness {
    ($($item:item)*) => { $($item)* };
}

/// Without `test-fixtures` the harness selection does not exist, and neither do these items.
#[cfg(not(feature = "test-fixtures"))]
#[macro_export]
macro_rules! with_loopback_harness {
    ($($item:item)*) => {};
}

/// Whether `mode` is the experimental loopback harness selection of operator decision D1, the one
/// selection a live fast-path shell may run under.
#[cfg(feature = "test-fixtures")]
pub fn is_loopback_harness(mode: envelope::SelectionMode) -> bool {
    mode == envelope::SelectionMode::ExperimentalLoopbackHarness
}

/// Without `test-fixtures` the harness selection does not exist, so no selection is it.
#[cfg(not(feature = "test-fixtures"))]
pub fn is_loopback_harness(_mode: envelope::SelectionMode) -> bool {
    false
}

/// The typed rejection of a fast-path model input, one variant per validator family.
///
/// The core never names a `molten` failure class; the shell maps every rejection to one, so the
/// typed reason survives until that outer boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Rejection {
    Acceleration(crate::acceleration::compose::CompatibilityIssue),
    Classifier(crate::acceleration::charter::ClassifierContractIssue),
    Conflict(crate::commute::ConflictContractIssue),
    DualPath(crate::acceleration::tether::DualPathIssue),
    Evidence(crate::acceleration::ledger::EvidenceIssue),
    FastAcceptance(crate::acceleration::accept::AcceptanceIssue),
    FastAttempt(crate::acceleration::muster::AttemptIssue),
    Fault(crate::hazard::FaultScenarioIssue),
    Ledger(crate::quorate::LedgerIssue),
    Profile(crate::envelope::ProfileIssue),
    Recovery(crate::succession::RecoveryIssue),
    Routing(crate::acceleration::helm::course::RoutingIssue),
}

impl core::fmt::Display for Rejection {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Acceleration(issue) => write!(formatter, "acceleration-compatibility:{issue}"),
            Self::Classifier(issue) => write!(formatter, "conflict-classifier:{issue}"),
            Self::Conflict(issue) => write!(formatter, "conflict-contract:{issue}"),
            Self::DualPath(issue) => write!(formatter, "dual-path:{issue}"),
            Self::Evidence(issue) => write!(formatter, "acceleration-evidence:{issue}"),
            Self::FastAcceptance(issue) => write!(formatter, "fast-acceptance:{issue}"),
            Self::FastAttempt(issue) => write!(formatter, "fast-attempt:{issue}"),
            Self::Fault(issue) => write!(formatter, "fault-scenario:{issue}"),
            Self::Ledger(issue) => write!(formatter, "application-ledger:{issue}"),
            Self::Profile(issue) => write!(formatter, "model-profile:{issue}"),
            Self::Recovery(issue) => write!(formatter, "view-change-recovery:{issue}"),
            Self::Routing(issue) => write!(formatter, "routing-profile:{issue}"),
        }
    }
}

impl core::error::Error for Rejection {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Acceleration(issue) => Some(issue),
            Self::Classifier(issue) => Some(issue),
            Self::Conflict(issue) => Some(issue),
            Self::DualPath(issue) => Some(issue),
            Self::Evidence(issue) => Some(issue),
            Self::FastAcceptance(issue) => Some(issue),
            Self::FastAttempt(issue) => Some(issue),
            Self::Fault(issue) => Some(issue),
            Self::Ledger(issue) => Some(issue),
            Self::Profile(issue) => Some(issue),
            Self::Recovery(issue) => Some(issue),
            Self::Routing(issue) => Some(issue),
        }
    }
}

impl From<crate::acceleration::compose::CompatibilityIssue> for Rejection {
    fn from(issue: crate::acceleration::compose::CompatibilityIssue) -> Self {
        Self::Acceleration(issue)
    }
}

impl From<crate::acceleration::helm::course::RoutingIssue> for Rejection {
    fn from(issue: crate::acceleration::helm::course::RoutingIssue) -> Self {
        Self::Routing(issue)
    }
}

impl From<crate::acceleration::charter::ClassifierContractIssue> for Rejection {
    fn from(issue: crate::acceleration::charter::ClassifierContractIssue) -> Self {
        Self::Classifier(issue)
    }
}

impl From<crate::acceleration::accept::AcceptanceIssue> for Rejection {
    fn from(issue: crate::acceleration::accept::AcceptanceIssue) -> Self {
        Self::FastAcceptance(issue)
    }
}

impl From<crate::acceleration::muster::AttemptIssue> for Rejection {
    fn from(issue: crate::acceleration::muster::AttemptIssue) -> Self {
        Self::FastAttempt(issue)
    }
}

impl From<crate::acceleration::tether::DualPathIssue> for Rejection {
    fn from(issue: crate::acceleration::tether::DualPathIssue) -> Self {
        Self::DualPath(issue)
    }
}

impl From<crate::acceleration::ledger::EvidenceIssue> for Rejection {
    fn from(issue: crate::acceleration::ledger::EvidenceIssue) -> Self {
        Self::Evidence(issue)
    }
}

impl From<crate::commute::ConflictContractIssue> for Rejection {
    fn from(issue: crate::commute::ConflictContractIssue) -> Self {
        Self::Conflict(issue)
    }
}

impl From<crate::hazard::FaultScenarioIssue> for Rejection {
    fn from(issue: crate::hazard::FaultScenarioIssue) -> Self {
        Self::Fault(issue)
    }
}

impl From<crate::quorate::LedgerIssue> for Rejection {
    fn from(issue: crate::quorate::LedgerIssue) -> Self {
        Self::Ledger(issue)
    }
}

impl From<crate::envelope::ProfileIssue> for Rejection {
    fn from(issue: crate::envelope::ProfileIssue) -> Self {
        Self::Profile(issue)
    }
}

impl From<crate::succession::RecoveryIssue> for Rejection {
    fn from(issue: crate::succession::RecoveryIssue) -> Self {
        Self::Recovery(issue)
    }
}
