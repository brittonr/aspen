//! Two-node happy path: real gossip delivery evidence feeds the clearance import and admission.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::support::*;
use super::mesh::*;
use crate::custody::*;

#[test]
fn remote_clearance_live_multihost_two_node_happy_path_uses_real_receive_evidence() {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let mut live = two_node_live().await;
        let refs = two_node_refs(&live.roots.requester_store);
        let request = send_two_node_request(&mut live, &refs).await;
        let response = send_two_node_response(&mut live, &request).await;
        let imported = import_two_node_workflow(&live.roots.requester_store, &refs, &request, &response);
        assert_two_node_import(&imported, &request, &response);
        assert_two_node_admission(&live.roots.requester_store, refs, imported);
        live.shutdown().await;
    });
}

struct TwoNodeRefs {
    requester_ref: String,
    peer_ref: String,
    object_ref: String,
    remote_ref: String,
    policy: String,
    authority: String,
    support: String,
    index: String,
    remote_gc: String,
}

struct SentRequest {
    send: RemoteGcClearanceLiveRequestSend,
    receive: crate::daemon_core::ControlLiveIngressReceive,
}

struct SentResponse {
    send: RemoteGcClearanceLiveResponseSend,
    receive: crate::daemon_core::ControlLiveIngressReceive,
}

fn two_node_refs(root: &std::path::Path) -> TwoNodeRefs {
    let requester_ref = fake_ref("two-node-requester");
    let peer_ref = fake_ref("two-node-peer");
    let object_ref = fake_ref("two-node-object");
    let remote_ref = fake_ref("two-node-remote");
    assert_ne!(requester_ref, peer_ref);
    assert_ne!(object_ref, remote_ref);
    let [policy, authority, support, index, remote_gc] = seed_set(SeedSetInput {
        root,
        label: "two-node",
        requester_ref: &requester_ref,
        object_ref: &object_ref,
        remote_refs: std::slice::from_ref(&remote_ref),
    });
    TwoNodeRefs {
        requester_ref,
        peer_ref,
        object_ref,
        remote_ref,
        policy,
        authority,
        support,
        index,
        remote_gc,
    }
}

async fn send_two_node_request(live: &mut TwoNodeLive, refs: &TwoNodeRefs) -> SentRequest {
    let send = send_remote_gc_clearance_live_request(RemoteGcClearanceLiveRequestSendInput {
        root: &live.roots.requester_store,
        requester_node_root: Some(&live.roots.requester_node),
        peer_ticket_value: &live.peer_live.ticket.value,
        requester_node_id: "requester-node",
        peer_node_id: "peer-node",
        topic: live.topic,
        sequence: 1,
        max_attempts: crate::daemon_core::DEFAULT_CONTROL_LIVE_SEND_ATTEMPTS,
        join_timeout_ms: 10_000,
        requester_ref: &refs.requester_ref,
        peer_ref: &refs.peer_ref,
        object_ref: &refs.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &refs.remote_ref,
        policy_ref: &refs.policy,
        authority_ref: &refs.authority,
        retention_evidence_refs: std::slice::from_ref(&refs.support),
        peer_bootstrap_refs: &live.request_evidence.peer_bootstrap_refs,
        authority_refs: &live.request_evidence.authority_refs,
        policy_refs: &live.control_policy_refs,
        resource_refs: &live.control_resource_refs,
        transport_evidence_refs: &[],
    })
    .await
    .expect("two-node request send");
    let receipt = crate::daemon_core::parse_control_live_send_receipt(&send.send.send_receipt_value)
        .expect("request send receipt");
    assert_eq!(receipt.decision, "pass");
    assert!(send.send.transport_receipt_ref.is_some());
    let receive = receive_one_live_ingress(
        &live.roots.peer_node,
        live.topic,
        ReceiverNode("peer-node"),
        &mut live.peer_live.topic,
    )
    .await;
    assert!(receive.has_enqueued);
    assert_eq!(receive.envelope_ref, send.send.envelope_ref);
    SentRequest { send, receive }
}

async fn send_two_node_response(live: &mut TwoNodeLive, request: &SentRequest) -> SentResponse {
    let peer_response_evidence = vec![fake_ref("two-node-peer-reference-index")];
    let send = send_remote_gc_clearance_live_response(RemoteGcClearanceLiveResponseSendInput {
        root: &live.roots.peer_store,
        peer_node_root: Some(&live.roots.peer_node),
        requester_ticket_value: &live.requester_live.ticket.value,
        request_value: &request.send.request.value,
        peer_node_id: "peer-node",
        requester_node_id: "requester-node",
        topic: live.topic,
        sequence: 1,
        max_attempts: crate::daemon_core::DEFAULT_CONTROL_LIVE_SEND_ATTEMPTS,
        join_timeout_ms: 10_000,
        response_evidence_refs: &peer_response_evidence,
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        response_diagnostics: &[],
        peer_bootstrap_refs: &live.response_evidence.peer_bootstrap_refs,
        authority_refs: &live.response_evidence.authority_refs,
        policy_refs: &live.control_policy_refs,
        resource_refs: &live.control_resource_refs,
        transport_evidence_refs: &[],
    })
    .await
    .expect("two-node response send");
    let receipt = crate::daemon_core::parse_control_live_send_receipt(&send.send.send_receipt_value)
        .expect("response send receipt");
    assert_eq!(receipt.decision, "pass");
    assert!(send.send.transport_receipt_ref.is_some());
    let receive = receive_one_live_ingress(
        &live.roots.requester_node,
        live.topic,
        ReceiverNode("requester-node"),
        &mut live.requester_live.topic,
    )
    .await;
    assert!(receive.has_enqueued);
    assert_eq!(receive.envelope_ref, send.send.envelope_ref);
    SentResponse { send, receive }
}

fn import_two_node_workflow(
    root: &std::path::Path,
    refs: &TwoNodeRefs,
    request: &SentRequest,
    response: &SentResponse,
) -> RemoteGcClearanceLiveImportWorkflow {
    import_remote_gc_clearance_live_workflow(RemoteGcClearanceLiveImportWorkflowInput {
        root,
        request_value: &request.send.request.value,
        response_value: &response.send.response.value,
        request_control_value: &request.send.control_value,
        request_send_receipt_value: &request.send.send.send_receipt_value,
        request_receive_receipt_value: &request.receive.transport_receipt_value,
        request_ingress_ref: &request.receive.ingress_receipt_ref,
        response_control_value: &response.send.control_value,
        response_send_receipt_value: &response.send.send.send_receipt_value,
        response_receive_receipt_value: &response.receive.transport_receipt_value,
        response_ingress_ref: &response.receive.ingress_receipt_ref,
        expected_peer_ref: Some(&refs.peer_ref),
        expected_remote_ref: Some(&refs.remote_ref),
    })
    .expect("two-node import workflow")
}

fn assert_two_node_import(
    imported: &RemoteGcClearanceLiveImportWorkflow,
    request: &SentRequest,
    response: &SentResponse,
) {
    assert_eq!(imported.import.decision, "pass");
    assert_eq!(imported.workflow.decision, "pass");
    assert!(imported.workflow.diagnostics.is_empty());
    assert_eq!(
        imported.workflow.request_live_refs[1],
        request.send.send.transport_receipt_ref.clone().expect("request publish receipt")
    );
    assert_eq!(imported.workflow.request_live_refs[2], request.receive.transport_receipt_ref);
    assert_eq!(
        imported.workflow.response_live_refs[1],
        response.send.send.transport_receipt_ref.clone().expect("response publish receipt")
    );
    assert_eq!(imported.workflow.response_live_refs[2], response.receive.transport_receipt_ref);
}

fn assert_two_node_admission(root: &std::path::Path, refs: TwoNodeRefs, imported: RemoteGcClearanceLiveImportWorkflow) {
    let clearance_ref = imported.import.clearance_ref.expect("clearance stored");
    assert!(!clearance_ref.is_empty());
    let TwoNodeRefs {
        requester_ref,
        peer_ref,
        object_ref,
        remote_ref,
        policy,
        authority,
        support,
        index,
        remote_gc,
    } = refs;
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root,
        evidence: &DestructiveEvidence {
            requester_ref: Some(requester_ref),
            policy_refs: vec![policy],
            authority_refs: vec![authority],
            evidence_refs: vec![support],
            retained_refs: Vec::new(),
            remote_peer_refs: vec![peer_ref],
            remote_refs: vec![remote_ref],
            reference_index_refs: vec![index],
            remote_gc_refs: vec![remote_gc],
            remote_clearance_refs: vec![clearance_ref],
            is_reference_index_complete: true,
        },
        object_ref: &object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    })
    .expect("two-node destructive admission");
    assert_eq!(admission.decision, "pass");
}
