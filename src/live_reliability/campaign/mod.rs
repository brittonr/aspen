//! Guest-VM live cohort campaign driver (`molten reliability campaign`), which replaces the
//! private OnixOS VM rail for the Cloud Hypervisor guest cohort.
//!
//! The driver generates the admitted plan, signs and sends every operation the way
//! `molten reliability adapter` does, records semantic history v2, and injects faults over root
//! ssh (see [`faults`]): in-guest `systemctl kill -s SIGKILL`, an in-guest `inet molten-fault` nft
//! table, a guest reboot, or a SIGKILL of the guest's `cloud-hypervisor-<vm>` unit on its physical
//! host. After heal and recovery it takes the final reads and retains the campaign in the shapes
//! `molten reliability intake` reads.
//!
//! Effects go through the [`ports`] traits. The shell binds them to ssh and the live client; the
//! [`simulated`] cohort binds them for `--dry-run`, so CI exercises the driver without hosts.
//!
//! Every run is in denial mode. A dry run, a loopback run or a campaign result is never an
//! authority, release or production claim; [`bundle`] refuses dry-run summaries as evidence.

// Source files are grouped by responsibility under `admission/`, `execution/`, `faulting/`,
// `probes/`, `soaking/`, `evidence/`, `content/` and `simulation/`; the module paths stay flat.
pub(crate) mod admission;
pub mod content;
pub(crate) mod execution;
mod faulting;
mod probes;
#[path = "evidence.rs"]
mod proofs;
mod simulation;
mod soaking;

mod execution_facade {
    pub use super::admission::actions;
    pub use super::admission::config;
    pub use super::admission::tokens;
    pub use super::execution::driver;
    pub use super::execution::effects;
    pub use super::execution::ports;
    pub use super::execution::recorder;
    pub use super::execution::workload;
    pub use super::faulting::faults;
    pub use super::faulting::retained;
    pub use super::faulting::verify;
}

mod evidence_facade {
    pub use super::probes::membership;
    pub use super::probes::replay;
    pub use super::probes::runbook;
    pub use super::proofs::bundle;
    pub use super::proofs::classes;
    pub use super::proofs::coverage;
    pub use super::simulation::simulated;
    pub use super::soaking::sampler;
    pub use super::soaking::soak;
}

pub use self::evidence_facade::*;
pub use self::execution_facade::*;

/// The campaign summary schema; [`bundle`] admits only `mode = "live"` summaries.
pub const SUMMARY_SCHEMA: &str = "molten.live-cohort-campaign-summary.v1";

/// The only production posture a campaign may run under.
pub const DENIAL_MODE: &str = "denied";

/// Why a campaign input or recorded phase is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial(pub String);

impl Denial {
    pub fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }
}

impl core::fmt::Display for Denial {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "campaign-denied:{}", self.0)
    }
}

impl core::error::Error for Denial {}

impl From<Denial> for crate::failures::Failure {
    fn from(denial: Denial) -> Self {
        crate::failures::Failure::invalid_harness(denial.to_string())
    }
}

/// `blake3:<hex>` of exact bytes, the retained-file identity the intake recomputes.
pub fn digest(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}
