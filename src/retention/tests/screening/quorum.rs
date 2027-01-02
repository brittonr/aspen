//! Remote clearances must cover every remote and peer, be current, and retain nothing.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::support::*;
use crate::custody::*;

#[test]
fn destructive_admission_rejects_unreconciled_remote_clearance() {
    let root = temp_dir("retention-admission-remote-deny");
    let case = deny_case(&root);
    let refs = denial_refs(&root, &case);

    let mut partial = case.base();
    partial.remote_clearance_refs = vec![refs.partial];
    assert_denial(&root, &case, &partial, "partial remote denial", &["missing-remote", "missing-peer"]);

    let wrong_peer = case.scoped(refs.wrong_peer);
    assert_denial(&root, &case, &wrong_peer, "wrong peer denial", &["missing-peer"]);

    let stale = case.scoped(refs.stale);
    assert_denial(&root, &case, &stale, "stale remote denial", &["stale", "revoked"]);

    let retained = case.scoped(refs.retained);
    assert_denial(&root, &case, &retained, "retained remote denial", &["retained"]);

    let forged = case.scoped(fake_ref("forged-clearance"));
    assert_denial(&root, &case, &forged, "forged remote denial", &["unreadable"]);
}

struct DenyCase {
    requester: String,
    object: String,
    remotes: Vec<String>,
    peers: Vec<String>,
    wrong_peer: String,
    policy: String,
    authority: String,
    support: String,
    index: String,
    gc: String,
}

impl DenyCase {
    fn base(&self) -> DestructiveEvidence {
        DestructiveEvidence {
            requester_ref: Some(self.requester.clone()),
            policy_refs: vec![self.policy.clone()],
            authority_refs: vec![self.authority.clone()],
            evidence_refs: vec![self.support.clone()],
            retained_refs: Vec::new(),
            remote_peer_refs: self.peers.clone(),
            remote_refs: self.remotes.clone(),
            reference_index_refs: vec![self.index.clone()],
            remote_gc_refs: vec![self.gc.clone()],
            remote_clearance_refs: Vec::new(),
            is_reference_index_complete: true,
        }
    }

    fn scoped(&self, stored_ref: String) -> DestructiveEvidence {
        let mut evidence = self.base();
        evidence.remote_refs = vec![self.remotes[0].clone()];
        evidence.remote_peer_refs = vec![self.peers[0].clone()];
        evidence.remote_clearance_refs = vec![stored_ref];
        evidence
    }
}

struct DenyRefs {
    partial: String,
    wrong_peer: String,
    stale: String,
    retained: String,
}

struct ClearInput<'a> {
    root: &'a std::path::Path,
    case: &'a DenyCase,
    label: &'a str,
    peer: &'a str,
    remote: &'a str,
    is_current: bool,
    revoked_refs: &'a [String],
    retained_refs: &'a [String],
}

fn deny_case(root: &std::path::Path) -> DenyCase {
    let requester = fake_ref("requester-deny");
    let object = fake_ref("object-deny");
    let remotes = vec![fake_ref("remote-a"), fake_ref("remote-b")];
    let peers = vec![fake_ref("peer-a"), fake_ref("peer-b")];
    assert_eq!(remotes.len(), 2);
    assert_eq!(peers.len(), 2);
    let empty_refs: &[String] = &[];
    let [policy, authority, support, index, gc] = [
        (ADMISSION_KIND_POLICY, "policy-deny", empty_refs),
        (ADMISSION_KIND_AUTHORITY, "authority-deny", empty_refs),
        (ADMISSION_KIND_SUPPORTING_EVIDENCE, "support-deny", empty_refs),
        (ADMISSION_KIND_REFERENCE_INDEX, "index-deny", empty_refs),
        (ADMISSION_KIND_REMOTE_GC, "remote-gc-deny", remotes.as_slice()),
    ]
    .map(|(kind, label, remote_refs)| {
        seed_ref(SeedInput {
            root,
            kind,
            label: label.to_string(),
            requester_ref: &requester,
            object_ref: &object,
            remote_refs,
        })
    });
    DenyCase {
        requester,
        object,
        remotes,
        peers,
        wrong_peer: fake_ref("peer-wrong"),
        policy,
        authority,
        support,
        index,
        gc,
    }
}

fn clear_ref(input: ClearInput<'_>) -> String {
    store_clearance_fixture(ClearanceFixtureInput {
        root: input.root,
        label: input.label,
        requester_ref: &input.case.requester,
        peer_ref: input.peer,
        object_ref: &input.case.object,
        remote_ref: input.remote,
        policy_ref: &input.case.policy,
        authority_ref: &input.case.authority,
        is_current: input.is_current,
        revoked_refs: input.revoked_refs,
        retained_refs: input.retained_refs,
    })
}

fn denial_refs(root: &std::path::Path, case: &DenyCase) -> DenyRefs {
    let empty_refs: &[String] = &[];
    let revoked_refs = vec![fake_ref("remote-revocation")];
    let retained_refs = vec![fake_ref("remote-retained-object")];
    assert_eq!(revoked_refs.len(), 1);
    assert_eq!(retained_refs.len(), 1);
    DenyRefs {
        partial: clear_ref(ClearInput {
            root,
            case,
            label: "clearance-a",
            peer: &case.peers[0],
            remote: &case.remotes[0],
            is_current: true,
            revoked_refs: empty_refs,
            retained_refs: empty_refs,
        }),
        wrong_peer: clear_ref(ClearInput {
            root,
            case,
            label: "wrong-peer-clearance",
            peer: &case.wrong_peer,
            remote: &case.remotes[0],
            is_current: true,
            revoked_refs: empty_refs,
            retained_refs: empty_refs,
        }),
        stale: clear_ref(ClearInput {
            root,
            case,
            label: "stale-clearance",
            peer: &case.peers[0],
            remote: &case.remotes[0],
            is_current: false,
            revoked_refs: &revoked_refs,
            retained_refs: empty_refs,
        }),
        retained: clear_ref(ClearInput {
            root,
            case,
            label: "retained-clearance",
            peer: &case.peers[0],
            remote: &case.remotes[0],
            is_current: true,
            revoked_refs: empty_refs,
            retained_refs: &retained_refs,
        }),
    }
}

fn assert_denial(
    root: &std::path::Path,
    case: &DenyCase,
    evidence: &DestructiveEvidence,
    reason: &str,
    expected: &[&str],
) {
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root,
        evidence,
        object_ref: &case.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    })
    .expect(reason);
    assert_eq!(admission.decision, "deny");
    for needle in expected {
        assert!(
            admission.diagnostics.iter().any(|diagnostic| diagnostic.contains(needle)),
            "missing diagnostic {needle} in {:?}",
            admission.diagnostics
        );
    }
}
