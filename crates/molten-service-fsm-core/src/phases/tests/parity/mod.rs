//! Every canonical lifecycle record keeps the ref, and every validator denial keeps the message,
//! the shell produced before the extraction.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod denials;
mod goldens;
mod records;
mod transitions;

use goldens::*;
pub(crate) type RuntimeScopeCleanup = molten_dataspace_core::dataspace::RuntimeScopeCleanup;
pub(crate) type RuntimeSnapshot = molten_dataspace_core::dataspace::RuntimeSnapshot;
pub(crate) type RuntimeState = molten_dataspace_core::dataspace::RuntimeState;
pub(crate) type PendingTurn = molten_dataspace_core::journal::PendingTurn;
pub(crate) type RuntimeStep = molten_dataspace_core::journal::RuntimeStep;
pub(crate) type RuntimeTurnCause = molten_dataspace_core::journal::RuntimeTurnCause;
pub(crate) type RuntimeValue = molten_dataspace_core::datum::RuntimeValue;

use super::*;

pub(crate) fn cref(bytes: &[u8]) -> String {
    content_ref_from_bytes(bytes)
}

pub(crate) fn probe_ref(probe: &LifecycleProbe) -> String {
    molten_preserves_core::build::canonical_hash(&probe_to_value(probe))
}

pub(crate) fn backoff_ref(profile: &BackoffProfile) -> String {
    molten_preserves_core::build::canonical_hash(&backoff_profile_to_value(profile))
}

/// Every fixture ref, in fixture order.
fn fixture_refs() -> transitions::Refs {
    let mut refs = Vec::with_capacity(LIFECYCLE_REFS.len());
    transitions::transition_refs(&mut refs);
    transitions::turn_failure_refs(&mut refs);
    records::cleanup_refs(&mut refs);
    records::monitor_refs(&mut refs);
    records::supervisor_refs(&mut refs);
    records::service_assertion_refs(&mut refs);
    records::probe_refs(&mut refs);
    refs
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_lifecycle_record_keeps_the_shell_ref() {
    let refs = fixture_refs();
    assert_eq!(refs.len(), LIFECYCLE_REFS.len());
    for (fixture, reference) in &refs {
        assert_eq!(reference, golden_ref(fixture), "ref drift for {fixture}");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_receipt_validates_against_its_transition() {
    for (name, input) in transitions::transition_inputs() {
        let record = transition_record(&input).expect("record");
        let receipt = transition_receipt(&input).expect("receipt");
        let validation = validate_transition_receipt(
            &record.value,
            &receipt.value,
            Some(golden_ref(&format!("receipt.{name}.{}", receipt.decision))),
        )
        .expect("validation");
        assert_eq!(validation.diagnostics, receipt.diagnostics, "diagnostics for {name}");
    }
}
