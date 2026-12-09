//! Admission of cited evidence and remote clearance references: each cited reference must name a
//! stored, current, unrevoked, passing artifact of the expected kind scoped to the same requester,
//! object, class, and action.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

/// The requester, object, class, and action every admitted artifact must be scoped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmissionScope<'a> {
    pub requester_ref: Option<&'a str>,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefAdmission {
    pub diagnostics: Vec<String>,
    pub admitted_refs: Vec<String>,
    pub remote_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClearanceAdmission {
    pub diagnostics: Vec<String>,
    pub admitted_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub peer_refs: Vec<String>,
}

/// Evidence admission references of one kind; `required_remote_refs` binds `remote-gc` admissions.
#[derive(Debug, Clone, Copy)]
pub struct RefsQuery<'a> {
    pub refs: &'a [String],
    pub expected_kind: &'a str,
    pub scope: &'a AdmissionScope<'a>,
    pub required_remote_refs: &'a [String],
}

/// Remote clearance references with the remotes and peers they must cover.
#[derive(Debug, Clone, Copy)]
pub struct ClearanceQuery<'a> {
    pub refs: &'a [String],
    pub scope: &'a AdmissionScope<'a>,
    pub required_remote_refs: &'a [String],
    pub required_peer_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub authority_refs: &'a [String],
}

type StoreResult<T, S> = crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

const ADMISSION_NOTES: &str = "retention admission diagnostics";
const CLEARANCE_NOTES: &str = "retention remote clearance diagnostics";

/// Every `required` reference is among `admitted` (vacuously true when none are required).
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn has_all_refs(required: &[String], admitted: &[String]) -> bool {
    required.is_empty() || required.iter().all(|reference| admitted.iter().any(|candidate| candidate == reference))
}

impl AdmissionScope<'_> {
    /// The number of scope dimensions (requester, object, class, action) `cited` disagrees on.
    fn mismatch_count(&self, cited: &AdmissionScope<'_>) -> u64 {
        let mismatches = [
            self.requester_ref != cited.requester_ref,
            cited.object_ref != self.object_ref || cited.object_kind != self.object_kind,
            cited.retention_class != self.retention_class,
            cited.action != self.action,
        ];
        mismatches.iter().map(|is_mismatch| u64::from(*is_mismatch)).sum()
    }
}

fn admission_basics(
    query: &RefsQuery<'_>,
    reference: &str,
    admission: &crate::screen::consent::EvidenceAdmission,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<bool> {
    let kind = query.expected_kind;
    let failures = [
        (admission.admission_ref != reference, "admission-ref-mismatch"),
        (admission.kind != kind, "admission-kind-mismatch"),
        (admission.decision != "pass", "admission-not-pass"),
        (!admission.is_current, "admission-stale"),
        (!admission.revoked_refs.is_empty(), "admission-revoked"),
        (admission.bound_refs.is_empty(), "admission-empty-bound-refs"),
    ];
    let mut is_admitted = true;
    for (is_failed, note) in failures {
        if is_failed {
            is_admitted = false;
            push_note(diagnostics, format!("{kind}-{note}:{reference}"), ADMISSION_NOTES)?;
        }
    }
    Ok(is_admitted)
}

fn admission_required_refs(
    query: &RefsQuery<'_>,
    reference: &str,
    admission: &crate::screen::consent::EvidenceAdmission,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<bool> {
    let mut is_admitted = true;
    if query.expected_kind == ADMISSION_KIND_REFERENCE_INDEX && !admission.is_reference_index_complete {
        is_admitted = false;
        push_note(diagnostics, format!("reference-index-admission-incomplete:{reference}"), ADMISSION_NOTES)?;
    }
    if query.expected_kind == ADMISSION_KIND_REMOTE_GC {
        for required in query.required_remote_refs {
            if !admission.remote_refs.iter().any(|remote| remote == required) {
                is_admitted = false;
                let note = format!("remote-gc-admission-missing-remote:{reference}:{required}");
                push_note(diagnostics, note, ADMISSION_NOTES)?;
            }
        }
    }
    Ok(is_admitted)
}

/// Reads and checks every cited evidence admission of `query.expected_kind`.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn admit_evidence_refs<S: crate::port::Store + ?Sized>(
    store: &S,
    query: &RefsQuery<'_>,
) -> StoreResult<RefAdmission, S> {
    let mut outcome = RefAdmission::default();
    let mut mismatches = 0_u64;
    for reference in query.refs {
        let admission = match crate::screen::consent::read_evidence_admission(store, reference) {
            Ok(admission) => admission,
            Err(error) => {
                let note = format!("{}-admission-unreadable:{reference}:{error}", query.expected_kind);
                push_note(&mut outcome.diagnostics, note, ADMISSION_NOTES)?;
                continue;
            }
        };
        let is_basic = admission_basics(query, reference, &admission, &mut outcome.diagnostics)?;
        let cited = AdmissionScope {
            requester_ref: Some(admission.requester_ref.as_str()),
            object_ref: &admission.object_ref,
            object_kind: &admission.object_kind,
            retention_class: &admission.retention_class,
            action: &admission.action,
        };
        let scope_count = query.scope.mismatch_count(&cited);
        let is_bound = admission_required_refs(query, reference, &admission, &mut outcome.diagnostics)?;
        mismatches = mismatches.saturating_add(scope_count);
        if is_basic && scope_count == 0 && is_bound {
            push_bounded(&mut outcome.admitted_refs, admission.admission_ref, MAX_REFS, "retention admitted refs")?;
            for remote_ref in admission.remote_refs {
                push_bounded(&mut outcome.remote_refs, remote_ref, MAX_REFS, "retention admitted remote refs")?;
            }
        }
    }
    if !query.refs.is_empty() && outcome.admitted_refs.is_empty() && mismatches > 0 {
        push_note(
            &mut outcome.diagnostics,
            format!("{}-admission-scope-mismatch", query.expected_kind),
            ADMISSION_NOTES,
        )?;
    }
    Ok(outcome)
}

fn clearance_state(
    reference: &str,
    clearance: &crate::peer::slip::RemoteGcClearance,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<bool> {
    let failures = [
        (clearance.clearance_ref != reference, "remote-clearance-ref-mismatch", reference),
        (clearance.decision != "pass", "remote-clearance-not-pass", reference),
        (!clearance.is_current, "remote-clearance-stale", reference),
        (!clearance.revoked_refs.is_empty(), "remote-clearance-revoked", reference),
        (!clearance.retained_refs.is_empty(), "remote-clearance-retained", clearance.remote_ref.as_str()),
    ];
    let mut is_admitted = true;
    for (is_failed, note, subject) in failures {
        if is_failed {
            is_admitted = false;
            push_note(diagnostics, format!("{note}:{subject}"), CLEARANCE_NOTES)?;
        }
    }
    Ok(is_admitted)
}

fn clearance_bindings(
    query: &ClearanceQuery<'_>,
    clearance: &crate::peer::slip::RemoteGcClearance,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<bool> {
    let mut is_admitted = true;
    if !query.policy_refs.iter().any(|policy_ref| policy_ref == &clearance.policy_ref) {
        is_admitted = false;
        push_note(diagnostics, format!("remote-clearance-policy-mismatch:{}", clearance.remote_ref), CLEARANCE_NOTES)?;
    }
    if !query.authority_refs.iter().any(|authority_ref| authority_ref == &clearance.authority_ref) {
        is_admitted = false;
        let note = format!("remote-clearance-authority-mismatch:{}", clearance.remote_ref);
        push_note(diagnostics, note, CLEARANCE_NOTES)?;
    }
    Ok(is_admitted)
}

fn push_missing_clearances(query: &ClearanceQuery<'_>, outcome: &mut ClearanceAdmission) -> crate::failure::Result<()> {
    for required in query.required_remote_refs {
        if !outcome.remote_refs.iter().any(|remote| remote == required) {
            push_note(
                &mut outcome.diagnostics,
                format!("remote-clearance-missing-remote:{required}"),
                CLEARANCE_NOTES,
            )?;
        }
    }
    for required in query.required_peer_refs {
        if !outcome.peer_refs.iter().any(|peer| peer == required) {
            push_note(&mut outcome.diagnostics, format!("remote-clearance-missing-peer:{required}"), CLEARANCE_NOTES)?;
        }
    }
    Ok(())
}

fn collect_clearance(
    outcome: &mut ClearanceAdmission,
    clearance: crate::peer::slip::RemoteGcClearance,
) -> crate::failure::Result<()> {
    push_bounded(&mut outcome.admitted_refs, clearance.clearance_ref, MAX_REFS, "retention remote clearance refs")?;
    push_bounded(&mut outcome.remote_refs, clearance.remote_ref, MAX_REFS, "retention remote clearance remote refs")?;
    push_bounded(&mut outcome.peer_refs, clearance.peer_ref, MAX_REFS, "retention remote clearance peer refs")
}

/// Reads and checks every cited remote GC clearance, then names uncovered remotes and peers.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn admit_clearance_refs<S: crate::port::Store + ?Sized>(
    store: &S,
    query: &ClearanceQuery<'_>,
) -> StoreResult<ClearanceAdmission, S> {
    let mut outcome = ClearanceAdmission::default();
    let mut mismatches = 0_u64;
    for reference in query.refs {
        let clearance = match crate::peer::slip::read_remote_gc_clearance(store, reference) {
            Ok(clearance) => clearance,
            Err(error) => {
                let note = format!("remote-clearance-unreadable:{reference}:{error}");
                push_note(&mut outcome.diagnostics, note, CLEARANCE_NOTES)?;
                continue;
            }
        };
        let is_state_admitted = clearance_state(reference, &clearance, &mut outcome.diagnostics)?;
        let cited = AdmissionScope {
            requester_ref: Some(clearance.requester_ref.as_str()),
            object_ref: &clearance.object_ref,
            object_kind: &clearance.object_kind,
            retention_class: &clearance.retention_class,
            action: &clearance.action,
        };
        let scope_count = query.scope.mismatch_count(&cited);
        let is_bound = clearance_bindings(query, &clearance, &mut outcome.diagnostics)?;
        mismatches = mismatches.saturating_add(scope_count);
        if is_state_admitted && scope_count == 0 && is_bound {
            collect_clearance(&mut outcome, clearance)?;
        }
    }
    if !query.refs.is_empty() && outcome.admitted_refs.is_empty() && mismatches > 0 {
        push_note(&mut outcome.diagnostics, "remote-clearance-scope-mismatch", CLEARANCE_NOTES)?;
    }
    push_missing_clearances(query, &mut outcome)?;
    Ok(outcome)
}
