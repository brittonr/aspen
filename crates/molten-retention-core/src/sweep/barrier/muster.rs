//! The stored admissions and remote clearances behind a plan's gates, read once per plan.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

/// The evidence admissions of each kind a plan cites.
pub struct GateAdmissions {
    pub policy: crate::screen::sift::RefAdmission,
    pub authority: crate::screen::sift::RefAdmission,
    pub supporting: crate::screen::sift::RefAdmission,
    pub reference_index: crate::screen::sift::RefAdmission,
    pub remote_gc: crate::screen::sift::RefAdmission,
}

/// Everything the gates of one plan decide on.
pub struct GateInputs<'a> {
    pub input: &'a crate::sweep::draft::GcPlanInput<'a>,
    pub admissions: GateAdmissions,
    pub remote_clearance: crate::screen::sift::ClearanceAdmission,
    pub has_delete_authority: bool,
    pub has_remote_gc_clearance: bool,
}

fn gate_scope<'a>(input: &'a crate::sweep::draft::GcPlanInput<'a>) -> crate::screen::sift::AdmissionScope<'a> {
    crate::screen::sift::AdmissionScope {
        requester_ref: input.evidence.requester_ref.as_deref(),
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
    }
}

fn gate_admissions<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &crate::sweep::draft::GcPlanInput<'_>,
    scope: &crate::screen::sift::AdmissionScope<'_>,
) -> crate::sweep::StoreResult<GateAdmissions, S> {
    let evidence = input.evidence;
    let policy = crate::screen::sift::admit_evidence_refs(store, &crate::screen::sift::RefsQuery {
        refs: &evidence.policy_refs,
        expected_kind: ADMISSION_KIND_POLICY,
        scope,
        required_remote_refs: &[],
    })?;
    let authority = crate::screen::sift::admit_evidence_refs(store, &crate::screen::sift::RefsQuery {
        refs: &evidence.authority_refs,
        expected_kind: ADMISSION_KIND_AUTHORITY,
        scope,
        required_remote_refs: &[],
    })?;
    let supporting = crate::screen::sift::admit_evidence_refs(store, &crate::screen::sift::RefsQuery {
        refs: &evidence.evidence_refs,
        expected_kind: ADMISSION_KIND_SUPPORTING_EVIDENCE,
        scope,
        required_remote_refs: &[],
    })?;
    let reference_index = crate::screen::sift::admit_evidence_refs(store, &crate::screen::sift::RefsQuery {
        refs: &evidence.reference_index_refs,
        expected_kind: ADMISSION_KIND_REFERENCE_INDEX,
        scope,
        required_remote_refs: &[],
    })?;
    let remote_gc = crate::screen::sift::admit_evidence_refs(store, &crate::screen::sift::RefsQuery {
        refs: &evidence.remote_gc_refs,
        expected_kind: ADMISSION_KIND_REMOTE_GC,
        scope,
        required_remote_refs: &evidence.remote_refs,
    })?;
    debug_assert!(policy.admitted_refs.len() <= evidence.policy_refs.len());
    debug_assert!(authority.admitted_refs.len() <= evidence.authority_refs.len());
    Ok(GateAdmissions {
        policy,
        authority,
        supporting,
        reference_index,
        remote_gc,
    })
}

fn gate_remote_clearance<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &crate::sweep::draft::GcPlanInput<'_>,
    scope: &crate::screen::sift::AdmissionScope<'_>,
) -> crate::sweep::StoreResult<crate::screen::sift::ClearanceAdmission, S> {
    crate::screen::sift::admit_clearance_refs(store, &crate::screen::sift::ClearanceQuery {
        refs: &input.evidence.remote_clearance_refs,
        scope,
        required_remote_refs: &input.evidence.remote_refs,
        required_peer_refs: &input.evidence.remote_peer_refs,
        policy_refs: &input.evidence.policy_refs,
        authority_refs: &input.evidence.authority_refs,
    })
}

/// The local remote-GC plan and the peer clearances together cover every remote and peer.
fn is_clearance_complete(
    input: &crate::sweep::draft::GcPlanInput<'_>,
    remote_gc: &crate::screen::sift::RefAdmission,
    remote_clearance: &crate::screen::sift::ClearanceAdmission,
) -> bool {
    let evidence = input.evidence;
    let has_local_plan = crate::screen::sift::has_all_refs(&evidence.remote_refs, &remote_gc.remote_refs);
    let has_remote_refs = crate::screen::sift::has_all_refs(&evidence.remote_refs, &remote_clearance.remote_refs);
    let has_remote_peers = crate::screen::sift::has_all_refs(&evidence.remote_peer_refs, &remote_clearance.peer_refs);
    has_local_plan && has_remote_refs && has_remote_peers
}

/// Reads every admission and clearance the plan cites, policy first and remote clearances last.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn gate_inputs<'a, S: crate::port::Store + ?Sized>(
    store: &S,
    input: &'a crate::sweep::draft::GcPlanInput<'a>,
) -> crate::sweep::StoreResult<GateInputs<'a>, S> {
    let scope = gate_scope(input);
    let admissions = gate_admissions(store, input, &scope)?;
    let remote_clearance = gate_remote_clearance(store, input, &scope)?;
    let has_remote_gc_clearance = is_clearance_complete(input, &admissions.remote_gc, &remote_clearance);
    let has_delete_authority = is_destructive_action(input.action)
        && !admissions.authority.admitted_refs.is_empty()
        && !admissions.policy.admitted_refs.is_empty()
        && !admissions.supporting.admitted_refs.is_empty()
        && (!input.evidence.is_reference_index_complete || !admissions.reference_index.admitted_refs.is_empty())
        && has_remote_gc_clearance;
    Ok(GateInputs {
        input,
        admissions,
        remote_clearance,
        has_delete_authority,
        has_remote_gc_clearance,
    })
}
