//! Multihost sends still write their request and response artifacts when transport is denied.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::support::*;
use crate::custody::*;

#[test]
fn remote_clearance_live_multihost_request_and_response_send_write_artifacts_on_denied_transport() {
    let case = no_endpoint_case();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");

    let request = case_request(&runtime, &case);
    assert_eq!(request.request.peer_ref, case.peer);
    assert_send_denial(&request.send.send_receipt_value, Some("ticket has no endpoint addresses"));

    let response = case_response(&runtime, &case, &request);
    assert_eq!(response.response.request_ref, request.request.request_ref);
    assert_send_denial(&response.send.send_receipt_value, None);
}

struct TicketPair {
    requester_root: std::path::PathBuf,
    peer_root: std::path::PathBuf,
    peer_ticket: crate::daemon_core::ControlLiveTicket,
    requester_ticket: crate::daemon_core::ControlLiveTicket,
}

struct NoEndpointCase {
    root: std::path::PathBuf,
    nodes: TicketPair,
    requester: String,
    peer: String,
    object: String,
    remote: String,
    policy: String,
    authority: String,
    evidence: String,
}

fn ticket_pair() -> TicketPair {
    let requester_root = temp_dir("retention-remote-clearance-live-multihost-requester");
    let peer_root = temp_dir("retention-remote-clearance-live-multihost-peer");
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &requester_root,
        node_id: "requester-node",
    })
    .expect("init requester node");
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &peer_root,
        node_id: "peer-node",
    })
    .expect("init peer node");
    let policy = vec![fake_ref("multihost-ticket-policy")];
    let evidence = vec![fake_ref("multihost-ticket-evidence")];
    let peer_ticket =
        crate::daemon_core::export_control_live_ticket(&crate::daemon_core::ControlLiveTicketExportInput {
            state_root: &peer_root,
            topic: crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC,
            policy_refs: &policy,
            evidence_refs: &evidence,
        })
        .expect("peer ticket");
    let requester_ticket =
        crate::daemon_core::export_control_live_ticket(&crate::daemon_core::ControlLiveTicketExportInput {
            state_root: &requester_root,
            topic: crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC,
            policy_refs: &policy,
            evidence_refs: &evidence,
        })
        .expect("requester ticket");
    assert!(requester_root.exists());
    assert!(peer_root.exists());
    TicketPair {
        requester_root,
        peer_root,
        peer_ticket,
        requester_ticket,
    }
}

fn no_endpoint_case() -> NoEndpointCase {
    NoEndpointCase {
        root: temp_dir("retention-remote-clearance-live-multihost-send"),
        nodes: ticket_pair(),
        requester: fake_ref("multihost-send-requester"),
        peer: fake_ref("multihost-send-peer"),
        object: fake_ref("multihost-send-object"),
        remote: fake_ref("multihost-send-remote"),
        policy: fake_ref("multihost-send-policy"),
        authority: fake_ref("multihost-send-authority"),
        evidence: fake_ref("multihost-send-evidence"),
    }
}

fn case_request(runtime: &tokio::runtime::Runtime, case: &NoEndpointCase) -> RemoteGcClearanceLiveRequestSend {
    runtime
        .block_on(send_remote_gc_clearance_live_request(RemoteGcClearanceLiveRequestSendInput {
            root: &case.root,
            requester_node_root: Some(&case.nodes.requester_root),
            peer_ticket_value: &case.nodes.peer_ticket.value,
            requester_node_id: "requester-node",
            peer_node_id: "peer-node",
            topic: crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            max_attempts: 1,
            join_timeout_ms: 1,
            requester_ref: &case.requester,
            peer_ref: &case.peer,
            object_ref: &case.object,
            object_kind: "chunk",
            retention_class: CLASS_DURABLE_VALUE,
            action: ACTION_DELETE,
            remote_ref: &case.remote,
            policy_ref: &case.policy,
            authority_ref: &case.authority,
            retention_evidence_refs: std::slice::from_ref(&case.evidence),
            peer_bootstrap_refs: &[],
            authority_refs: &[],
            policy_refs: &[],
            resource_refs: &[],
            transport_evidence_refs: &[],
        }))
        .expect("request send")
}

fn case_response(
    runtime: &tokio::runtime::Runtime,
    case: &NoEndpointCase,
    request: &RemoteGcClearanceLiveRequestSend,
) -> RemoteGcClearanceLiveResponseSend {
    runtime
        .block_on(send_remote_gc_clearance_live_response(RemoteGcClearanceLiveResponseSendInput {
            root: &case.root,
            peer_node_root: Some(&case.nodes.peer_root),
            requester_ticket_value: &case.nodes.requester_ticket.value,
            request_value: &request.request.value,
            peer_node_id: "peer-node",
            requester_node_id: "requester-node",
            topic: crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            max_attempts: 1,
            join_timeout_ms: 1,
            response_evidence_refs: std::slice::from_ref(&case.evidence),
            retained_refs: &[],
            is_current: true,
            revoked_refs: &[],
            response_diagnostics: &[],
            peer_bootstrap_refs: &[],
            authority_refs: &[],
            policy_refs: &[],
            resource_refs: &[],
            transport_evidence_refs: &[],
        }))
        .expect("response send")
}

fn assert_send_denial(value: &preserves::IOValue, expected: Option<&str>) {
    let receipt = crate::daemon_core::parse_control_live_send_receipt(value).expect("send receipt");
    assert_eq!(receipt.decision, "deny");
    if let Some(needle) = expected {
        assert!(receipt.diagnostics.iter().any(|value| value.contains(needle)));
    }
}
