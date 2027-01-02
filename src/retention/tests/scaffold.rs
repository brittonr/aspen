//! Multi-artifact fixtures: a passing GC plan scope, a full GC flow, a live clearance case.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::support::*;
use crate::custody::*;

pub(super) struct PlanFixture {
    pub(super) requester_ref: String,
    pub(super) object_ref: String,
    pub(super) evidence: DestructiveEvidence,
}

pub(super) fn store_passing_plan_fixture(root: &std::path::Path, label: &str) -> PlanFixture {
    let requester_ref = fake_ref(&format!("{label}-requester"));
    let object_ref = fake_ref(&format!("{label}-object"));
    let peer_ref = fake_ref(&format!("{label}-peer"));
    let remote_ref = fake_ref(&format!("{label}-remote"));
    let remote_refs = std::slice::from_ref(&remote_ref);
    let [policy, authority, support, index, remote_gc] = seed_set(SeedSetInput {
        root,
        label,
        requester_ref: &requester_ref,
        object_ref: &object_ref,
        remote_refs,
    });
    let remote_clearance = store_clearance_fixture(ClearanceFixtureInput {
        root,
        label: &format!("{label}-clearance"),
        requester_ref: &requester_ref,
        peer_ref: &peer_ref,
        object_ref: &object_ref,
        remote_ref: &remote_ref,
        policy_ref: &policy,
        authority_ref: &authority,
        is_current: true,
        revoked_refs: &[],
        retained_refs: &[],
    });
    assert_ne!(requester_ref, object_ref);
    assert!(!remote_clearance.is_empty());
    PlanFixture {
        requester_ref: requester_ref.clone(),
        object_ref,
        evidence: DestructiveEvidence {
            requester_ref: Some(requester_ref),
            policy_refs: vec![policy],
            authority_refs: vec![authority],
            evidence_refs: vec![support],
            retained_refs: Vec::new(),
            remote_peer_refs: vec![peer_ref],
            remote_refs: vec![remote_ref],
            reference_index_refs: vec![index],
            remote_gc_refs: vec![remote_gc],
            remote_clearance_refs: vec![remote_clearance],
            is_reference_index_complete: true,
        },
    }
}

pub(super) struct Flow {
    pub(super) plan: GcPlan,
    pub(super) apply: GcApply,
    pub(super) execution: GcExecutionGate,
    pub(super) audit: GcAudit,
}

pub(super) fn passing_flow(root: &std::path::Path, fixture: &PlanFixture, subsystem: &str) -> Flow {
    let plan = store_gc_plan(GcPlanInput {
        root,
        subsystem,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store plan");
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply plan");
    let execution = store_gc_execution_gate(GcExecutionGateInput {
        root,
        subsystem,
        action: ACTION_DELETE,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: Some(&apply.apply_ref),
    })
    .expect("store execution");
    let audit = audit_gc_execution(GcAuditInput {
        root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit execution");
    assert!(!plan.plan_ref.is_empty());
    assert!(!audit.audit_ref.is_empty());
    Flow {
        plan,
        apply,
        execution,
        audit,
    }
}

pub(super) struct LiveCase {
    pub(super) requester: String,
    pub(super) peer: String,
    pub(super) object: String,
    pub(super) remote: String,
    pub(super) policy: String,
    pub(super) authority: String,
    pub(super) support: String,
    pub(super) index: String,
    pub(super) gc: String,
}

pub(super) fn live_case(root: &std::path::Path, label: &str) -> LiveCase {
    let requester = fake_ref(&format!("{label}-requester"));
    let peer = fake_ref(&format!("{label}-peer"));
    let object = fake_ref(&format!("{label}-object"));
    let remote = fake_ref(&format!("{label}-remote"));
    let seeds = seed_set(SeedSetInput {
        root,
        label,
        requester_ref: &requester,
        object_ref: &object,
        remote_refs: std::slice::from_ref(&remote),
    });
    let [policy, authority, support, index, gc] = seeds;
    assert_ne!(requester, peer);
    assert_ne!(object, remote);
    LiveCase {
        requester,
        peer,
        object,
        remote,
        policy,
        authority,
        support,
        index,
        gc,
    }
}

pub(super) fn assert_case_pass(root: &std::path::Path, case: &LiveCase, clearance: String) {
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root,
        evidence: &DestructiveEvidence {
            requester_ref: Some(case.requester.clone()),
            policy_refs: vec![case.policy.clone()],
            authority_refs: vec![case.authority.clone()],
            evidence_refs: vec![case.support.clone()],
            retained_refs: Vec::new(),
            remote_peer_refs: vec![case.peer.clone()],
            remote_refs: vec![case.remote.clone()],
            reference_index_refs: vec![case.index.clone()],
            remote_gc_refs: vec![case.gc.clone()],
            remote_clearance_refs: vec![clearance],
            is_reference_index_complete: true,
        },
        object_ref: &case.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    })
    .expect("admit live clearance");
    assert_eq!(admission.decision, "pass");
    assert!(admission.has_remote_gc_clearance);
}

pub(super) struct Pair {
    pub(super) request_value: molten_preserves_core::model::PackedValue,
    pub(super) response_value: molten_preserves_core::model::PackedValue,
    pub(super) request_ref: String,
    pub(super) response_ref: String,
}

pub(super) fn pair_with_label(root: &std::path::Path, case: &LiveCase, label: &str) -> Pair {
    let request = store_remote_gc_clearance_request(root, &RemoteGcClearanceRequestInput {
        requester_ref: &case.requester,
        peer_ref: &case.peer,
        object_ref: &case.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &case.remote,
        policy_ref: &case.policy,
        authority_ref: &case.authority,
        evidence_refs: std::slice::from_ref(&case.support),
    })
    .expect("request");
    let response = store_remote_gc_clearance_response(RemoteGcClearanceResponseInput {
        root,
        request_value: &request.value,
        evidence_refs: &[fake_ref(label)],
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("response");
    assert!(!request.request_ref.is_empty());
    assert!(!response.response_ref.is_empty());
    Pair {
        request_value: request.value,
        response_value: response.value,
        request_ref: request.request_ref,
        response_ref: response.response_ref,
    }
}

/// Scope and GC plan refs of a candidate-explain fixture; every other ref list stays empty.
pub(super) struct ExplainFixtureInput<'a> {
    pub(super) object_ref: &'a str,
    pub(super) object_kind: Option<&'a str>,
    pub(super) retention_class: Option<&'a str>,
    pub(super) action: Option<&'a str>,
    pub(super) subsystem: Option<&'a str>,
    pub(super) gc_plan_refs: &'a [String],
}

/// The shell's candidate-explain record with only GC plan refs listed (no input validation).
pub(super) fn explain_fixture_value(input: &ExplainFixtureInput<'_>) -> preserves::IOValue {
    let empty = text_sequence(&[]);
    let value = crate::codec::record("retention-candidate-explain-v1", vec![
        crate::codec::string(crate::codec::RETENTION_CANDIDATE_EXPLAIN_SCHEMA),
        crate::codec::record("object", vec![
            crate::codec::string(input.object_ref),
            optional_ref_record(input.object_kind),
        ]),
        crate::codec::record("filters", vec![
            crate::codec::record("class", vec![optional_ref_record(input.retention_class)]),
            crate::codec::record("action", vec![optional_ref_record(input.action)]),
            crate::codec::record("subsystem", vec![optional_ref_record(input.subsystem)]),
        ]),
        crate::codec::record("pins", vec![empty.clone()]),
        crate::codec::record("admissions", vec![empty.clone()]),
        crate::codec::record("remote-clearances", vec![empty.clone()]),
        crate::codec::record("remote-clearance-imports", vec![empty.clone()]),
        crate::codec::record("gc-plans", vec![text_sequence(input.gc_plan_refs)]),
        crate::codec::record("gc-applies", vec![empty.clone()]),
        crate::codec::record("gc-executes", vec![empty.clone()]),
        crate::codec::record("gc-audits", vec![empty.clone()]),
        crate::codec::record("retention-receipts", vec![empty.clone()]),
        crate::codec::record("tombstones", vec![empty.clone()]),
        crate::codec::record("diagnostics", vec![empty]),
        checks_record(&[
            ("read-only-explain", "pass"),
            ("catalog-discovery-only", "pass"),
            ("normal-admission-still-required", "pass"),
            ("plan-apply-execute-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]);
    assert!(value.is_record());
    assert!(!input.object_ref.is_empty());
    value
}
