//! The destructive admission: whether the cited evidence of a destructive action is complete,
//! admitted, and scoped, and whether it grants delete authority and remote GC clearance.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::screen::sift::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestructiveAdmission {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub admitted_refs: Vec<String>,
    pub has_delete_authority: bool,
    pub has_remote_gc_clearance: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DestructiveAdmissionInput<'a> {
    pub evidence: &'a crate::screen::dossier::DestructiveEvidence,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
}

type StoreResult<T, S> = crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

/// The admissions of every evidence kind and of the remote clearances.
struct AdmitSet {
    policy: RefAdmission,
    authority: RefAdmission,
    supporting: RefAdmission,
    reference_index: RefAdmission,
    remote_gc: RefAdmission,
    remote_clearance: ClearanceAdmission,
}

fn admit_set<S: crate::port::Store + ?Sized>(
    store: &S,
    evidence: &crate::screen::dossier::DestructiveEvidence,
    scope: &AdmissionScope<'_>,
) -> StoreResult<AdmitSet, S> {
    let admit = |refs: &[String], expected_kind: &str, required_remote_refs: &[String]| {
        admit_evidence_refs(store, &RefsQuery {
            refs,
            expected_kind,
            scope,
            required_remote_refs,
        })
    };
    debug_assert!(!scope.object_ref.is_empty());
    debug_assert!(!scope.action.is_empty());
    Ok(AdmitSet {
        policy: admit(&evidence.policy_refs, ADMISSION_KIND_POLICY, &[])?,
        authority: admit(&evidence.authority_refs, ADMISSION_KIND_AUTHORITY, &[])?,
        supporting: admit(&evidence.evidence_refs, ADMISSION_KIND_SUPPORTING_EVIDENCE, &[])?,
        reference_index: admit(&evidence.reference_index_refs, ADMISSION_KIND_REFERENCE_INDEX, &[])?,
        remote_gc: admit(&evidence.remote_gc_refs, ADMISSION_KIND_REMOTE_GC, &evidence.remote_refs)?,
        remote_clearance: admit_clearance_refs(store, &ClearanceQuery {
            refs: &evidence.remote_clearance_refs,
            scope,
            required_remote_refs: &evidence.remote_refs,
            required_peer_refs: &evidence.remote_peer_refs,
            policy_refs: &evidence.policy_refs,
            authority_refs: &evidence.authority_refs,
        })?,
    })
}

fn has_required_remote_refs(evidence: &crate::screen::dossier::DestructiveEvidence, set: &AdmitSet) -> bool {
    has_all_refs(&evidence.remote_refs, &set.remote_gc.remote_refs)
        && has_all_refs(&evidence.remote_refs, &set.remote_clearance.remote_refs)
        && has_all_refs(&evidence.remote_peer_refs, &set.remote_clearance.peer_refs)
}

fn collect_outputs(mut diagnostics: Vec<String>, set: AdmitSet) -> crate::failure::Result<(Vec<String>, Vec<String>)> {
    let notes = [
        set.policy.diagnostics,
        set.authority.diagnostics,
        set.supporting.diagnostics,
        set.reference_index.diagnostics,
        set.remote_gc.diagnostics,
        set.remote_clearance.diagnostics,
    ];
    for note in notes.into_iter().flatten() {
        push_note(&mut diagnostics, note, "retention admission diagnostics")?;
    }
    let refs = [
        set.policy.admitted_refs,
        set.authority.admitted_refs,
        set.supporting.admitted_refs,
        set.reference_index.admitted_refs,
        set.remote_gc.admitted_refs,
        set.remote_clearance.admitted_refs,
    ];
    let mut admitted_refs = Vec::new();
    for reference in refs.into_iter().flatten() {
        push_bounded(&mut admitted_refs, reference, MAX_REFS, "retention admitted refs")?;
    }
    debug_assert!(u64::try_from(diagnostics.len()).is_ok_and(|n| n <= MAX_DIAGNOSTICS));
    debug_assert!(u64::try_from(admitted_refs.len()).is_ok_and(|n| n <= MAX_REFS));
    Ok((diagnostics, admitted_refs))
}

/// Admits the cited evidence of a destructive action against its object and action scope.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn admit_destructive_evidence<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &DestructiveAdmissionInput<'_>,
) -> StoreResult<DestructiveAdmission, S> {
    let evidence = input.evidence;
    crate::screen::dossier::validate_destructive_evidence(evidence)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention admission object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention admission object kind"))?;
    validate_class(input.retention_class)?;
    validate_action(input.action)?;
    let initial_diagnostics = crate::screen::dossier::destructive_evidence_diagnostics(evidence, input.action)?;
    let scope = AdmissionScope {
        requester_ref: evidence.requester_ref.as_deref(),
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
    };
    let set = admit_set(store, evidence, &scope)?;
    let has_remote_refs = has_required_remote_refs(evidence, &set);
    let has_delete_authority = is_destructive_action(input.action)
        && !set.authority.admitted_refs.is_empty()
        && !set.policy.admitted_refs.is_empty()
        && !set.supporting.admitted_refs.is_empty()
        && (!evidence.is_reference_index_complete || !set.reference_index.admitted_refs.is_empty())
        && has_remote_refs;
    let (diagnostics, admitted_refs) = collect_outputs(initial_diagnostics, set)?;
    debug_assert!(!has_delete_authority || has_remote_refs);
    debug_assert!(!has_delete_authority || is_destructive_action(input.action));
    Ok(DestructiveAdmission {
        decision: pass_or_deny(diagnostics.is_empty()).to_string(),
        diagnostics,
        admitted_refs,
        has_delete_authority,
        has_remote_gc_clearance: has_remote_refs,
    })
}
