//! Byte parity with the `molten` shell before extraction, against the captures in `goldens.rs`.

use molten_preserves_core::fault::*;

use super::cases::*;
use super::goldens::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[verify molten.node_runtime.profile_startup_receipt_binding]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_resolution_keeps_its_captured_refs_and_decision() {
    let cases = resolutions();
    assert_eq!(cases.len(), RESOLUTIONS.len());
    for ((label, resolved), (expected_label, decision, config_ref, resolution_ref, profile_ref)) in
        cases.into_iter().zip(RESOLUTIONS)
    {
        assert_eq!(label, *expected_label);
        let resolved = resolved.expect(label);
        assert_eq!(resolved.decision, *decision, "{label} decision");
        assert_eq!(resolved.config_ref, *config_ref, "{label} config");
        assert_eq!(resolved.resolution_ref, *resolution_ref, "{label} resolution");
        assert_eq!(resolved.profile_metadata_refs, vec![profile_ref.to_string(), resolution_ref.to_string()]);
        assert_eq!(canonical_hash(&resolved.config_value), *config_ref, "{label} config value");
        assert_eq!(canonical_hash(&resolved.resolution_value), *resolution_ref, "{label} resolution value");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_rejection_keeps_its_captured_shell_message_and_class() {
    let cases = rejections();
    assert_eq!(cases.len(), REJECTIONS.len());
    for ((label, resolved), (expected_label, message)) in cases.into_iter().zip(REJECTIONS) {
        assert_eq!(label, *expected_label);
        let error = resolved.expect_err(label);
        assert_eq!(error.failure_kind(), FailureKind::InvalidHarness, "{label} class");
        assert_eq!(error.to_string(), *message, "{label} message");
    }
}
