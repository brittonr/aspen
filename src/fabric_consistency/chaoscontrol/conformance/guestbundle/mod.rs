//! Pure, fail-closed admission of ChaosControl guest-execution bundles as external supporting
//! evidence. The shell reads bytes; this core verifies the campaign signatures under the
//! disposable key the policy names, the trust record, a declared-source binding to the measured
//! Molten closure, the retained artifacts, observer completeness, run bounds, faults, the
//! recomputed guest history, Molten's own chain projection rules, the verdict and the replay class
//! under ChaosControl's class rules, then emits a canonical receipt or a typed rejection. It
//! performs no I/O, and nothing it admits grants authority.

pub use super::admission::ImportIssue;

#[path = "chain.rs"]
mod chain;
#[path = "identity.rs"]
mod identity;
#[path = "admit.rs"]
mod intake;
#[path = "format/model.rs"]
mod model;
#[path = "observer.rs"]
mod observer;
#[path = "receipt.rs"]
mod receipt;
#[path = "replay.rs"]
mod replay;
#[path = "format/runtypes.rs"]
mod runtypes;
#[path = "format/sshsig.rs"]
mod sshsig;

pub use identity::interpreted_locations;
pub use model::*;
pub use receipt::retained_inputs;
pub use runtypes::*;

/// Decode and admit an independently supplied guest-execution policy.
pub fn expected_json(bytes: &[u8]) -> Result<ExpectedGuestExecution, ImportIssue> {
    let expected = super::admission::decode_bounded(bytes, MAX_GUEST_MEMBER_BYTES)?;
    policy(&expected)?;
    Ok(expected)
}

/// Admit one guest-execution bundle and encode its canonical external-evidence receipt.
// r[impl molten.testing.chaoscontrol_smr_evidence]
// r[impl molten.testing.chaoscontrol_smr_boundary]
pub fn import(inputs: &GuestInputs) -> Result<ImportedGuest, ImportIssue> {
    let expected = expected_json(inputs.expected.as_bytes())?;
    let admitted = admit(&expected, inputs)?;
    receipt::encode(&expected, inputs, &admitted)
}

/// One retained run after its bytes are verified against the signed bundle.
struct RetainedRun<'a> {
    pub bundle: &'a GuestExecutionBundle,
    pub sources: &'a [chaoscontrol_smr::observation::guest::GuestSource],
    pub config: &'a RunConfig,
    pub records: &'a [chaoscontrol_smr::observation::ProtocolObservation],
    pub drains: &'a [chaoscontrol_smr::observation::Drain],
}

struct Admitted {
    pub bundle: GuestExecutionBundle,
    pub profile_ref: String,
    pub workload_profile_ref: String,
    pub trust_ref: String,
    pub closure: identity::DeclaredSources,
    pub observer: observer::CompletenessFacts,
    pub run: observer::RunFacts,
    pub faults: observer::FaultFacts,
    pub history: chaoscontrol_smr::HistoryReport,
    pub molten_violations: Vec<chain::MoltenViolation>,
    pub replay: replay::ClassFacts,
}

// r[impl molten.testing.chaoscontrol_smr_claim_boundary]
fn policy(expected: &ExpectedGuestExecution) -> Result<(chaoscontrol_smr::SmrWorkloadPlan, String), ImportIssue> {
    let producer = &expected.producer;
    let is_revision = producer.tool_revision.len() == 40
        && producer.tool_revision.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if expected.schema != GUEST_EXPECTED_SCHEMA
        || producer.revision != GUEST_PRODUCER_REVISION
        || producer.tool != GUEST_PRODUCER_TOOL
        || !is_revision
    {
        return Err(ImportIssue::Schema);
    }
    // Guest execution admits exactly one claim; every promotion is denied before any evidence.
    if expected.claim != BUNDLE_CLAIM {
        return Err(ImportIssue::Claim);
    }
    let class = chaoscontrol_smr::observation::guest::EvidenceClass::GuestExecution;
    chaoscontrol_smr::observation::guest::validate_claim(class, &expected.claim).map_err(|_| ImportIssue::Claim)?;
    let replayed = match &expected.replay {
        ExpectedReplay::NotReplayed {} => None,
        ExpectedReplay::SnapshotBacked {
            original_execution_ref, ..
        } => Some(original_execution_ref),
    };
    let references = [
        Some(&expected.boundary_ref),
        Some(&expected.closure.manifest_ref),
        Some(&expected.closure.executable_ref),
        Some(&expected.adapter_ref),
        Some(&expected.launch_contract_ref),
        expected.fault_schedule_ref.as_ref(),
        replayed,
    ];
    for reference in references.into_iter().flatten() {
        crate::preserves_rail::validate_content_ref(reference).map_err(|_| ImportIssue::Policy)?;
    }
    let plan = chaoscontrol_smr::admit_profile(&expected.workload).map_err(|_| ImportIssue::Policy)?;
    let profile_ref = expected.protocol.admit().map_err(|_| ImportIssue::Policy)?;
    Ok((plan, profile_ref))
}

use self::intake::*;
use super::admission;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
