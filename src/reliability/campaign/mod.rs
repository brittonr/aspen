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
#[path = "admission/actions.rs"]
pub mod actions;
#[path = "evidence/bundle.rs"]
pub mod bundle;
#[path = "evidence/classes.rs"]
pub mod classes;
#[path = "admission/config.rs"]
pub mod config;
#[path = "content/content.rs"]
pub mod content;
#[path = "evidence/coverage.rs"]
pub mod coverage;
#[path = "execution/driver.rs"]
pub mod driver;
#[path = "execution/effects.rs"]
pub mod effects;
#[path = "faulting/faults.rs"]
pub mod faults;
#[path = "probes/membership.rs"]
pub mod membership;
#[path = "execution/ports.rs"]
pub mod ports;
#[path = "execution/recorder.rs"]
pub mod recorder;
#[path = "probes/replay.rs"]
pub mod replay;
#[path = "faulting/retained.rs"]
pub mod retained;
#[path = "probes/runbook.rs"]
pub mod runbook;
#[path = "soaking/sampler.rs"]
pub mod sampler;
#[path = "simulation/simulated.rs"]
pub mod simulated;
#[path = "soaking/soak.rs"]
pub mod soak;
#[path = "admission/tokens.rs"]
pub mod tokens;
#[path = "faulting/verify.rs"]
pub mod verify;
#[path = "execution/workload.rs"]
pub mod workload;

#[cfg(test)]
#[path = "evidence/bundletests.rs"]
mod bundletests;
#[cfg(test)]
#[path = "admission/configtests.rs"]
mod configtests;
#[cfg(test)]
#[path = "content/contentauthtests.rs"]
mod contentauthtests;
#[cfg(test)]
#[path = "content/contentfixtures.rs"]
pub(crate) mod contentfixtures;
#[cfg(test)]
#[path = "admission/selectionfixtures.rs"]
pub(crate) mod contentselections;
#[cfg(test)]
#[path = "content/contenttests.rs"]
mod contenttests;
#[cfg(test)]
#[path = "evidence/coveragetests.rs"]
mod coveragetests;
#[cfg(test)]
#[path = "simulation/disklossbindtests.rs"]
mod disklossbindtests;
#[cfg(test)]
#[path = "faulting/disklosstests.rs"]
mod disklosstests;
#[cfg(test)]
#[path = "execution/drivertests.rs"]
mod drivertests;
#[cfg(test)]
#[path = "simulation/leadertests.rs"]
mod leadertests;
#[cfg(test)]
#[path = "faulting/phasetests.rs"]
mod phasetests;
#[cfg(test)]
#[path = "simulation/readinesstests.rs"]
mod readinesstests;
#[cfg(test)]
#[path = "simulation/retrytests.rs"]
mod retrytests;
#[cfg(test)]
#[path = "soaking/soaktests.rs"]
mod soaktests;
#[cfg(test)]
#[path = "admission/testsupport.rs"]
mod testsupport;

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
