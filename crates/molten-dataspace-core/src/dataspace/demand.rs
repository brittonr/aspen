//! The retractable service demand vocabulary.
//!
//! A demand is a requirement, not a counter: one live demand record per owner and service. The
//! demand assertion is owned by the demanding scope, so retracting it withdraws the demand and
//! owner-scope cleanup removes a dead demander's facts with the rest of its scope.

pub const SERVICE_DEMAND_SCHEMA: &str = "runtime-service-demand-v1";

/// The two demand forms. Dependency-gated demand waits for the declared dependencies; force-run
/// demand bypasses that order only because the record declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceDemandKind {
    DependencyGated,
    ForceRun,
}

impl ServiceDemandKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DependencyGated => "dependency-gated",
            Self::ForceRun => "force-run",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "dependency-gated" => Some(Self::DependencyGated),
            "force-run" => Some(Self::ForceRun),
            _ => None,
        }
    }

    /// The explicit precedence of one demand form over another for the same demander and service.
    /// Force-run outranks dependency-gated regardless of the order in which the records are read or
    /// how their names sort.
    pub const fn precedence(self) -> u8 {
        match self {
            Self::DependencyGated => 0,
            Self::ForceRun => 1,
        }
    }
}
