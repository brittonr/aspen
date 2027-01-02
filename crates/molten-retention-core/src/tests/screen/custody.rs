// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! Remote clearance admission and the destructive admission decision over stored artifacts.

use super::*;

/// The holder peer and the policy and authority a remote clearance binds.
struct Holder {
    peer: String,
    policy: String,
    authority: String,
}

struct HolderPolicy<'a> {
    policy: &'a str,
    authority: &'a str,
}

fn holder(binding: HolderPolicy<'_>) -> Holder {
    Holder {
        peer: token("peer"),
        policy: binding.policy.to_string(),
        authority: binding.authority.to_string(),
    }
}

fn grant<'a>(fx: &'a Fixture, holder: &'a Holder) -> RemoteGcClearanceInput<'a> {
    RemoteGcClearanceInput {
        decision: "pass",
        requester_ref: &fx.requester,
        peer_ref: &holder.peer,
        object_ref: &fx.object,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &fx.remote[0],
        policy_ref: &holder.policy,
        authority_ref: &holder.authority,
        evidence_refs: &[],
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    }
}

fn granted(store: &mut MemoryStore, input: &RemoteGcClearanceInput<'_>) -> String {
    store.insert(Directory::RemoteClearances, &remote_gc_clearance_value(input).expect("clearance value"))
}

fn cleared(store: &MemoryStore, fx: &Fixture, holder: &Holder, refs: &[String]) -> ClearanceAdmission {
    let policy_refs = [holder.policy.clone()];
    let authority_refs = [token("authority")];
    let query = ClearanceQuery {
        refs,
        scope: &fx.scope(),
        required_remote_refs: &fx.remote,
        required_peer_refs: std::slice::from_ref(&holder.peer),
        policy_refs: &policy_refs,
        authority_refs: &authority_refs,
    };
    admit_clearance_refs(store, &query).expect("clearance admission")
}

#[test]
fn admitted_grants_cover_their_remote_and_peer() {
    let fx = fixture();
    let peer = holder(HolderPolicy {
        policy: &token("policy"),
        authority: &token("authority"),
    });
    let mut store = MemoryStore::default();
    let reference = granted(&mut store, &grant(&fx, &peer));
    assert_eq!(cleared(&store, &fx, &peer, std::slice::from_ref(&reference)), ClearanceAdmission {
        diagnostics: Vec::new(),
        admitted_refs: vec![reference],
        remote_refs: fx.remote.clone(),
        peer_refs: vec![peer.peer.clone()],
    });
}

#[test]
fn failed_stale_revoked_and_retaining_grants_are_named() {
    let fx = fixture();
    let peer = holder(HolderPolicy {
        policy: &token("policy"),
        authority: &token("authority"),
    });
    let mut store = MemoryStore::default();
    let input = RemoteGcClearanceInput {
        decision: "deny",
        is_current: false,
        revoked_refs: &fx.bound,
        retained_refs: &fx.bound,
        ..grant(&fx, &peer)
    };
    let reference = granted(&mut store, &input);
    let remote = &fx.remote[0];
    assert_eq!(cleared(&store, &fx, &peer, std::slice::from_ref(&reference)).diagnostics, [
        format!("remote-clearance-not-pass:{reference}"),
        format!("remote-clearance-stale:{reference}"),
        format!("remote-clearance-revoked:{reference}"),
        format!("remote-clearance-retained:{remote}"),
        format!("remote-clearance-missing-remote:{remote}"),
        format!("remote-clearance-missing-peer:{}", peer.peer),
    ]);
}

#[test]
fn policy_and_authority_bindings_must_match_the_cited_refs() {
    let fx = fixture();
    let peer = holder(HolderPolicy {
        policy: &token("policy"),
        authority: &token("other-authority"),
    });
    let mut store = MemoryStore::default();
    let reference = granted(&mut store, &grant(&fx, &peer));
    let unbound = holder(HolderPolicy {
        policy: &token("other-policy"),
        authority: &token("other-authority"),
    });
    let remote = &fx.remote[0];
    assert_eq!(cleared(&store, &fx, &unbound, &[reference]).diagnostics, [
        format!("remote-clearance-policy-mismatch:{remote}"),
        format!("remote-clearance-authority-mismatch:{remote}"),
        format!("remote-clearance-missing-remote:{remote}"),
        format!("remote-clearance-missing-peer:{}", peer.peer),
    ]);
}

#[test]
fn out_of_scope_and_unreadable_grants_are_named() {
    let fx = fixture();
    let peer = holder(HolderPolicy {
        policy: &token("policy"),
        authority: &token("authority"),
    });
    let mut store = MemoryStore::default();
    let input = RemoteGcClearanceInput {
        action: ACTION_TOMBSTONE,
        ..grant(&fx, &peer)
    };
    let elsewhere = granted(&mut store, &input);
    let missing = token("missing-grant");
    let remote = &fx.remote[0];
    assert_eq!(cleared(&store, &fx, &peer, &[elsewhere, missing.clone()]).diagnostics, [
        format!("remote-clearance-unreadable:{missing}:io error: missing remote-clearances/{missing}"),
        "remote-clearance-scope-mismatch".to_string(),
        format!("remote-clearance-missing-remote:{remote}"),
        format!("remote-clearance-missing-peer:{}", peer.peer),
    ]);
}

/// Stores one passing admission of every local kind and returns the evidence citing them.
fn admitted_evidence(store: &mut MemoryStore, fx: &Fixture) -> DestructiveEvidence {
    DestructiveEvidence {
        requester_ref: Some(fx.requester.clone()),
        policy_refs: vec![stored(store, &fx.admission(ADMISSION_KIND_POLICY))],
        authority_refs: vec![stored(store, &fx.admission(ADMISSION_KIND_AUTHORITY))],
        evidence_refs: vec![stored(store, &fx.admission(ADMISSION_KIND_SUPPORTING_EVIDENCE))],
        reference_index_refs: vec![stored(store, &fx.admission(ADMISSION_KIND_REFERENCE_INDEX))],
        is_reference_index_complete: true,
        ..DestructiveEvidence::default()
    }
}

fn admitted(store: &MemoryStore, fx: &Fixture, evidence: &DestructiveEvidence) -> DestructiveAdmission {
    let input = DestructiveAdmissionInput {
        evidence,
        object_ref: &fx.object,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    };
    admit_destructive_evidence(store, &input).expect("destructive admission")
}

#[test]
fn complete_local_evidence_grants_delete_authority() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let evidence = admitted_evidence(&mut store, &fx);
    let expected_refs = [
        evidence.policy_refs.clone(),
        evidence.authority_refs.clone(),
        evidence.evidence_refs.clone(),
        evidence.reference_index_refs.clone(),
    ]
    .concat();
    assert_eq!(admitted(&store, &fx, &evidence), DestructiveAdmission {
        decision: "pass".to_string(),
        diagnostics: Vec::new(),
        admitted_refs: expected_refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    });
}

#[test]
fn remote_copies_need_a_plan_and_a_matching_grant() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let local = admitted_evidence(&mut store, &fx);
    let peer = holder(HolderPolicy {
        policy: &local.policy_refs[0],
        authority: &local.authority_refs[0],
    });
    let plan = EvidenceAdmissionInput {
        remote_refs: &fx.remote,
        ..fx.admission(ADMISSION_KIND_REMOTE_GC)
    };
    let evidence = DestructiveEvidence {
        remote_refs: fx.remote.clone(),
        remote_peer_refs: vec![peer.peer.clone()],
        remote_gc_refs: vec![stored(&mut store, &plan)],
        remote_clearance_refs: vec![granted(&mut store, &grant(&fx, &peer))],
        ..local
    };
    let admission = admitted(&store, &fx, &evidence);
    assert_eq!(admission.decision, "pass");
    assert_eq!((admission.has_delete_authority, admission.has_remote_gc_clearance), (true, true));
    assert_eq!(admission.admitted_refs[4..], [
        evidence.remote_gc_refs[0].clone(),
        evidence.remote_clearance_refs[0].clone()
    ]);
    let unplanned = DestructiveEvidence {
        remote_gc_refs: Vec::new(),
        ..evidence
    };
    let denied = admitted(&store, &fx, &unplanned);
    assert_eq!(denied.diagnostics, ["remote-gc-evidence-missing"]);
    assert_eq!((denied.has_delete_authority, denied.has_remote_gc_clearance), (false, false));
}

#[test]
fn stale_authority_and_missing_evidence_deny() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let stale = EvidenceAdmissionInput {
        is_current: false,
        ..fx.admission(ADMISSION_KIND_AUTHORITY)
    };
    let evidence = DestructiveEvidence {
        authority_refs: vec![stored(&mut store, &stale)],
        ..admitted_evidence(&mut store, &fx)
    };
    let denied = admitted(&store, &fx, &evidence);
    assert_eq!(denied.diagnostics, [format!("authority-admission-stale:{}", evidence.authority_refs[0])]);
    assert_eq!(denied.decision, "deny");
    assert!(!denied.has_delete_authority);
    let empty = admitted(&store, &fx, &DestructiveEvidence::default());
    assert_eq!(empty.diagnostics, [
        "retention-requester-missing",
        "retention-policy-missing",
        "delete-authority-missing",
        "retention-evidence-missing",
        "incomplete-reference-proof",
    ]);
    assert_eq!((empty.has_delete_authority, empty.has_remote_gc_clearance), (false, true));
}

#[test]
fn destructive_admission_validates_its_scope_first() {
    let fx = fixture();
    let evidence = DestructiveEvidence::default();
    let input = DestructiveAdmissionInput {
        evidence: &evidence,
        object_ref: &fx.object,
        object_kind: "",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    };
    let expected = KernelError::invalid_harness("retention admission object kind cannot be empty");
    assert_eq!(admit_destructive_evidence(&MemoryStore::default(), &input), Err(PortError::Kernel(expected)));
}
