use super::super::super::*;
use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// An opaque diagnostic stays detached: it binds the one admitted cohort,
/// claims only detached diagnostics, and never counts toward a slot.
// r[impl molten.world_replay_boundary.opaque_native]
pub(super) fn detached_blockers(
    inventory: &PlaybackSourceManifest,
    diagnostics: &[OpaquePlaybackDiagnostic],
) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(MAX_REPLAY_BOUNDARY_BLOCKERS);
    for diagnostic in diagnostics {
        let reference = diagnostic.descriptor_ref.clone();
        if inventory.opaque_diagnostic_cohort_ref.as_deref() != Some(diagnostic.cohort_ref.as_str()) {
            blockers.push(PlaybackEdgeBlocker::OpaqueCohortMismatch(reference.clone()));
        }
        if diagnostic.claims != [OpaqueDiagnosticClaim::DetachedDiagnostic] {
            blockers.push(PlaybackEdgeBlocker::OpaqueOverclaim(reference.clone()));
        }
        if !valid_reference(&diagnostic.descriptor_ref) {
            blockers.push(PlaybackEdgeBlocker::InvalidRecord("opaque-descriptor-ref"));
        }
        if let Some(native) = &diagnostic.native_process {
            blockers.extend(native_process_blockers(diagnostic, native));
        }
    }
    blockers
}

/// A native-process binding stays exact and detached: it must name the same
/// descriptor and cohort, declare a current replay class, stay within record
/// and non-claim bounds, and keep every text field bounded. It never satisfies
/// a slot or changes a semantic decision.
// r[impl molten.world_replay_boundary.opaque_native]
fn native_process_blockers(
    diagnostic: &OpaquePlaybackDiagnostic,
    native: &NativeProcessDiagnostic,
) -> Vec<PlaybackEdgeBlocker> {
    let mut blockers = Vec::with_capacity(4);
    let reference = diagnostic.descriptor_ref.clone();
    if native.descriptor_ref != diagnostic.descriptor_ref || !valid_reference(&native.descriptor_ref) {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("native-process-descriptor"));
    }
    if !valid_reference(&native.profile_ref) {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("native-process-profile"));
    }
    if native.producer_cohort != diagnostic.cohort_ref {
        blockers.push(PlaybackEdgeBlocker::OpaqueCohortMismatch(reference.clone()));
    }
    if native.record_count == 0 || native.record_count > MAX_NATIVE_PROCESS_RECORDS {
        blockers.push(PlaybackEdgeBlocker::InvalidRecord("native-process-records"));
    }
    if native.non_claims.is_empty()
        || native.non_claims.len() > MAX_NATIVE_PROCESS_NON_CLAIMS
        || native
            .non_claims
            .iter()
            .any(|claim| claim.is_empty() || claim.len() > MAX_NATIVE_PROCESS_TEXT_BYTES)
    {
        blockers.push(PlaybackEdgeBlocker::OpaqueOverclaim(reference.clone()));
    }
    debug_assert!(!blockers.is_empty() || native.producer_cohort == diagnostic.cohort_ref);
    debug_assert!(
        !blockers.is_empty() || (native.record_count > 0 && native.record_count <= MAX_NATIVE_PROCESS_RECORDS)
    );
    blockers
}
