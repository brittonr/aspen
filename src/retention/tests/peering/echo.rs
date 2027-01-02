//! One-process live loopback: request and response cross two local nodes and import a clearance.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::custody::*;

#[test]
fn remote_clearance_live_loopback_imports_peer_clearance_for_destructive_admission() {
    let root = temp_dir("retention-remote-clearance-live-loopback");
    let requester_node_root = temp_dir("retention-live-requester-node");
    let peer_node_root = temp_dir("retention-live-peer-node");
    let requester_node_id = "retention-live-requester";
    let peer_node_id = "retention-live-peer";
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &requester_node_root,
        node_id: requester_node_id,
    })
    .expect("init requester node");
    crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &peer_node_root,
        node_id: peer_node_id,
    })
    .expect("init peer node");
    let request_live = live_direction_refs(&peer_node_root, requester_node_id, DirectionLabel("request"));
    let response_live = live_direction_refs(&requester_node_root, peer_node_id, DirectionLabel("response"));
    let case = live_case(&root, "live");
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    let live = runtime
        .block_on(run_remote_gc_clearance_live_loopback(RemoteGcClearanceLiveLoopbackInput {
            root: &root,
            requester_node_root: &requester_node_root,
            peer_node_root: &peer_node_root,
            requester_node_id,
            peer_node_id,
            topic: crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC,
            request_sequence: 1,
            response_sequence: 1,
            requester_ref: &case.requester,
            peer_ref: &case.peer,
            object_ref: &case.object,
            object_kind: "chunk",
            retention_class: CLASS_DURABLE_VALUE,
            action: ACTION_DELETE,
            remote_ref: &case.remote,
            policy_ref: &case.policy,
            authority_ref: &case.authority,
            retention_evidence_refs: std::slice::from_ref(&case.support),
            response_evidence_refs: &[fake_ref("live-peer-evidence")],
            retained_refs: &[],
            is_current: true,
            revoked_refs: &[],
            response_diagnostics: &[],
            request_peer_bootstrap_refs: &request_live.peer_bootstrap_refs,
            request_authority_refs: &request_live.authority_refs,
            request_policy_refs: &request_live.policy_refs,
            request_resource_refs: &request_live.resource_refs,
            request_transport_evidence_refs: &request_live.evidence_refs,
            response_peer_bootstrap_refs: &response_live.peer_bootstrap_refs,
            response_authority_refs: &response_live.authority_refs,
            response_policy_refs: &response_live.policy_refs,
            response_resource_refs: &response_live.resource_refs,
            response_transport_evidence_refs: &response_live.evidence_refs,
        }))
        .expect("live loopback");
    assert_eq!(live.workflow.decision, "pass");
    assert_eq!(live.import.decision, "pass");
    let clearance_ref = live.import.clearance_ref.clone().expect("live clearance imported");
    assert_case_pass(&root, &case, clearance_ref);
}

struct LiveDirectionRefs {
    peer_bootstrap_refs: Vec<String>,
    authority_refs: Vec<String>,
    policy_refs: Vec<String>,
    resource_refs: Vec<String>,
    evidence_refs: Vec<String>,
}

struct DirectionLabel<'a>(&'a str);

/// Exports `root`'s live ticket, admits `peer_id` against it, and grants `peer_id` the `gate`
/// operation.
fn live_direction_refs(root: &std::path::Path, peer_id: &str, label: DirectionLabel<'_>) -> LiveDirectionRefs {
    let label = label.0;
    let policy_refs = vec![fake_ref(&format!("{label}-node-policy"))];
    let resource_refs = vec![fake_ref(&format!("{label}-node-resource"))];
    let evidence_refs = vec![fake_ref(&format!("{label}-node-evidence"))];
    let ticket = crate::daemon_core::export_control_live_ticket(&crate::daemon_core::ControlLiveTicketExportInput {
        state_root: root,
        topic: crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
    })
    .expect("export live ticket");
    let loopback_endpoint = crate::daemon_core::loopback_sender_endpoint_id(root).expect("loopback sender endpoint id");
    let admission = crate::daemon_core::admit_control_live_peer(&crate::daemon_core::ControlLivePeerAdmitInput {
        state_root: root,
        ticket_value: &ticket.value,
        peer_id,
        peer_endpoint_id: Some(&loopback_endpoint),
        sequence: 1,
        expires_at: None,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
    })
    .expect("admit live peer");
    assert_eq!(admission.decision, "pass");
    let operations = vec!["gate".to_string()];
    let revocation_refs = Vec::new();
    let authority_value =
        crate::daemon_core::control_authority_grant_value(&crate::daemon_core::ControlAuthorityGrantInput {
            peer_id,
            node_id: &ticket.node_id,
            operations: &operations,
            target_scope: "*",
            resource_scope: "*",
            epoch: 1,
            expires_at: None,
            policy_refs: &policy_refs,
            revocation_refs: &revocation_refs,
            evidence_refs: &evidence_refs,
        })
        .expect("authority grant value");
    let authority =
        crate::daemon_core::import_control_authority_grant(root, &authority_value).expect("import authority grant");
    assert!(!authority.grant_ref.is_empty());
    LiveDirectionRefs {
        peer_bootstrap_refs: vec![admission.admission_ref],
        authority_refs: vec![authority.grant_ref],
        policy_refs,
        resource_refs,
        evidence_refs,
    }
}
