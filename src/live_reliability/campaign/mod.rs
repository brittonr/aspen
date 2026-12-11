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
mod admission;
pub mod content;
mod evidence;
mod execution;
mod faulting;
mod probes;
mod simulation;
mod soaking;

pub use self::admission::actions;
pub use self::admission::config;
#[cfg(test)]
pub(crate) use self::admission::contentselections;
#[cfg(test)]
use self::admission::testsupport;
pub use self::admission::tokens;
#[cfg(test)]
pub(crate) use self::content::contentfixtures;
pub use self::evidence::bundle;
pub use self::evidence::classes;
pub use self::evidence::coverage;
pub use self::execution::driver;
#[cfg(test)]
use self::execution::drivertests;
pub use self::execution::effects;
pub use self::execution::ports;
pub use self::execution::recorder;
pub use self::execution::workload;
pub use self::faulting::faults;
pub use self::faulting::retained;
pub use self::faulting::verify;
pub use self::probes::membership;
pub use self::probes::replay;
pub use self::probes::runbook;
pub use self::simulation::simulated;
pub use self::soaking::sampler;
pub use self::soaking::soak;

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
