//! Request/response import and the live workflow record deny wrong, retained and tampered answers.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::custody::*;

#[test]
fn remote_clearance_workflow_imports_peer_clearance_and_denies_wrong_request() {
    let root = temp_dir("retention-remote-clearance-workflow");
    let case = live_case(&root, "workflow");
    let pair = pair_with_label(&root, &case, "workflow-peer-evidence");

    let import = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root: &root,
        request_value: &pair.request_value,
        response_value: &pair.response_value,
        expected_peer_ref: Some(&case.peer),
        expected_remote_ref: Some(&case.remote),
    })
    .expect("import clearance");
    assert_eq!(import.decision, "pass");
    let clearance_ref = import.clearance_ref.clone().expect("clearance imported");
    assert_case_pass(&root, &case, clearance_ref);

    let wrong_request = store_remote_gc_clearance_request(&root, &RemoteGcClearanceRequestInput {
        requester_ref: &case.requester,
        peer_ref: &case.peer,
        object_ref: &fake_ref("workflow-wrong-object"),
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &case.remote,
        policy_ref: &fake_ref("workflow-wrong-policy"),
        authority_ref: &fake_ref("workflow-wrong-authority"),
        evidence_refs: &[],
    })
    .expect("store wrong request");
    let wrong_import = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root: &root,
        request_value: &wrong_request.value,
        response_value: &pair.response_value,
        expected_peer_ref: Some(&case.peer),
        expected_remote_ref: Some(&case.remote),
    })
    .expect("deny wrong request import");
    assert_eq!(wrong_import.decision, "deny");
    assert!(wrong_import.clearance_ref.is_none());
    assert!(wrong_import.diagnostics.iter().any(|diagnostic| diagnostic == "remote-clearance-wrong-request"));

    let tampered_response =
        crate::codec::record("not-a-remote-clearance-response", vec![crate::codec::string("tampered")]);
    let tampered_import = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root: &root,
        request_value: &pair.request_value,
        response_value: &tampered_response,
        expected_peer_ref: Some(&case.peer),
        expected_remote_ref: Some(&case.remote),
    })
    .expect("deny tampered response import");
    assert_eq!(tampered_import.decision, "deny");
    assert!(tampered_import.clearance_ref.is_none());
    assert!(
        tampered_import
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("remote-clearance-tampered-response"))
    );
}

#[test]
fn remote_clearance_live_workflow_denies_retained_wrong_peer_and_tampered_response() {
    let root = temp_dir("retention-remote-clearance-live-deny");
    let requester_ref = fake_ref("live-deny-requester");
    let peer_ref = fake_ref("live-deny-peer");
    let object_ref = fake_ref("live-deny-object");
    let remote_ref = fake_ref("live-deny-remote");
    let policy = fake_ref("live-deny-policy");
    let authority = fake_ref("live-deny-authority");
    let request = store_remote_gc_clearance_request(&root, &RemoteGcClearanceRequestInput {
        requester_ref: &requester_ref,
        peer_ref: &peer_ref,
        object_ref: &object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &remote_ref,
        policy_ref: &policy,
        authority_ref: &authority,
        evidence_refs: &[],
    })
    .expect("store live deny request");
    let live_refs = super::fake_live_refs("retained");

    assert_retained(&root, &request, &remote_ref, &live_refs);
    assert_tampered(
        &root,
        &request,
        TamperedPeer {
            peer_ref: &peer_ref,
            remote_ref: &remote_ref,
        },
        &live_refs,
    );
}

fn assert_retained(root: &std::path::Path, request: &RemoteGcClearanceRequest, remote_ref: &str, live_refs: &[String]) {
    let retained_ref = fake_ref("live-deny-retained");
    let response = store_remote_gc_clearance_response(RemoteGcClearanceResponseInput {
        root,
        request_value: &request.value,
        evidence_refs: &[],
        retained_refs: std::slice::from_ref(&retained_ref),
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store retained response");
    let wrong_peer_import = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root,
        request_value: &request.value,
        response_value: &response.value,
        expected_peer_ref: Some(&fake_ref("wrong-live-peer")),
        expected_remote_ref: Some(remote_ref),
    })
    .expect("wrong peer import");
    let retained_workflow = remote_gc_clearance_live_workflow_value(&RemoteGcClearanceLiveWorkflowValueInput {
        request_value: &request.value,
        response_value: &response.value,
        import_value: &wrong_peer_import.value,
        request_control_ref: &live_refs[0],
        request_publish_ref: &live_refs[1],
        request_receive_ref: &live_refs[2],
        request_ingress_ref: &live_refs[3],
        response_control_ref: &live_refs[4],
        response_publish_ref: &live_refs[5],
        response_receive_ref: &live_refs[6],
        response_ingress_ref: &live_refs[7],
        transport_diagnostics: &[],
    })
    .expect("retained live workflow value");
    let retained = parse_remote_gc_clearance_live_workflow(&retained_workflow).expect("parse retained live");
    assert_eq!(retained.decision, "deny");
    assert!(retained.diagnostics.iter().any(|diagnostic| diagnostic == "remote-clearance-retained"));
    assert!(
        retained
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "remote-clearance-expected-peer-mismatch")
    );
}

struct TamperedPeer<'a> {
    peer_ref: &'a str,
    remote_ref: &'a str,
}

fn assert_tampered(
    root: &std::path::Path,
    request: &RemoteGcClearanceRequest,
    peer: TamperedPeer<'_>,
    live_refs: &[String],
) {
    let tampered_response =
        crate::codec::record("not-a-remote-clearance-response", vec![crate::codec::string("tampered")]);
    let tampered_import = import_remote_gc_clearance_response(RemoteGcClearanceImportInput {
        root,
        request_value: &request.value,
        response_value: &tampered_response,
        expected_peer_ref: Some(peer.peer_ref),
        expected_remote_ref: Some(peer.remote_ref),
    })
    .expect("tampered import");
    let tampered_workflow = remote_gc_clearance_live_workflow_value(&RemoteGcClearanceLiveWorkflowValueInput {
        request_value: &request.value,
        response_value: &tampered_response,
        import_value: &tampered_import.value,
        request_control_ref: &live_refs[0],
        request_publish_ref: &live_refs[1],
        request_receive_ref: &live_refs[2],
        request_ingress_ref: &live_refs[3],
        response_control_ref: &live_refs[4],
        response_publish_ref: &live_refs[5],
        response_receive_ref: &live_refs[6],
        response_ingress_ref: &live_refs[7],
        transport_diagnostics: &[],
    })
    .expect("tampered live workflow value");
    let tampered = parse_remote_gc_clearance_live_workflow(&tampered_workflow).expect("parse tampered live");
    assert_eq!(tampered.decision, "deny");
    assert!(
        tampered
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("remote-clearance-live-tampered-response"))
    );
}
