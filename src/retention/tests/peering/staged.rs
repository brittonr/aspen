//! Multihost import binds explicit send and receive receipts to the request and response legs.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::custody::*;

#[test]
fn remote_clearance_live_multihost_import_workflow_binds_explicit_send_receive_evidence() {
    let root = temp_dir("retention-remote-clearance-live-multihost");
    let material = fixture_material(&root);
    let clearance_ref = assert_import_pass(&root, &material);
    let wrong_request_receive = super::fake_live_transport_receipt(super::FakeTransportSpec {
        operation: "publish",
        node_id: "wrong-peer-node",
        envelope_label: "wrong-request-envelope",
        ingress_ref: &fake_ref("wrong-request-ingress"),
    });
    assert_wrong_receive(&root, &material, &wrong_request_receive);
    assert_case_pass(&root, &material.case, clearance_ref);
}

struct Traffic {
    request_ingress: String,
    response_ingress: String,
    request_receive: preserves::IOValue,
    response_receive: preserves::IOValue,
    request_send: preserves::IOValue,
    response_send: preserves::IOValue,
}

struct Material {
    case: LiveCase,
    request_value: molten_preserves_core::model::PackedValue,
    response_value: molten_preserves_core::model::PackedValue,
    request_control: preserves::IOValue,
    response_control: preserves::IOValue,
    traffic: Traffic,
}

fn control_values(pair: &Pair) -> (preserves::IOValue, preserves::IOValue) {
    let request_control = super::live_control_value(&super::LiveControlInput {
        target_ref: &pair.request_ref,
        payload_ref: None,
        evidence_refs: std::slice::from_ref(&pair.request_ref),
    })
    .expect("request control")
    .1;
    let response_control = super::live_control_value(&super::LiveControlInput {
        target_ref: &pair.response_ref,
        payload_ref: Some(&pair.request_ref),
        evidence_refs: &[pair.request_ref.clone(), pair.response_ref.clone()],
    })
    .expect("response control")
    .1;
    (request_control, response_control)
}

fn traffic_values() -> Traffic {
    let request_ingress = fake_ref("multihost-request-ingress");
    let response_ingress = fake_ref("multihost-response-ingress");
    let request_publish = fake_ref("multihost-request-publish");
    let response_publish = fake_ref("multihost-response-publish");
    assert_ne!(request_ingress, response_ingress);
    assert_ne!(request_publish, response_publish);
    let request_receive = super::fake_live_transport_receipt(super::FakeTransportSpec {
        operation: "receive",
        node_id: "peer-node",
        envelope_label: "request-envelope",
        ingress_ref: &request_ingress,
    });
    let response_receive = super::fake_live_transport_receipt(super::FakeTransportSpec {
        operation: "receive",
        node_id: "requester-node",
        envelope_label: "response-envelope",
        ingress_ref: &response_ingress,
    });
    let request_send = super::fake_live_send_receipt(super::FakeSendSpec {
        from_peer: "requester-node",
        to_node: "peer-node",
        envelope_label: "request-envelope",
        transport_ref: &request_publish,
        ticket_label: "request-ticket",
    });
    let response_send = super::fake_live_send_receipt(super::FakeSendSpec {
        from_peer: "peer-node",
        to_node: "requester-node",
        envelope_label: "response-envelope",
        transport_ref: &response_publish,
        ticket_label: "response-ticket",
    });
    Traffic {
        request_ingress,
        response_ingress,
        request_receive,
        response_receive,
        request_send,
        response_send,
    }
}

fn fixture_material(root: &std::path::Path) -> Material {
    let case = live_case(root, "multihost");
    let pair = pair_with_label(root, &case, "multihost-peer-evidence");
    let (request_control, response_control) = control_values(&pair);
    Material {
        case,
        request_value: pair.request_value,
        response_value: pair.response_value,
        request_control,
        response_control,
        traffic: traffic_values(),
    }
}

fn import_with(
    root: &std::path::Path,
    material: &Material,
    request_receive: &preserves::IOValue,
) -> RemoteGcClearanceLiveImportWorkflow {
    import_remote_gc_clearance_live_workflow(RemoteGcClearanceLiveImportWorkflowInput {
        root,
        request_value: &material.request_value,
        response_value: &material.response_value,
        request_control_value: &material.request_control,
        request_send_receipt_value: &material.traffic.request_send,
        request_receive_receipt_value: request_receive,
        request_ingress_ref: &material.traffic.request_ingress,
        response_control_value: &material.response_control,
        response_send_receipt_value: &material.traffic.response_send,
        response_receive_receipt_value: &material.traffic.response_receive,
        response_ingress_ref: &material.traffic.response_ingress,
        expected_peer_ref: Some(&material.case.peer),
        expected_remote_ref: Some(&material.case.remote),
    })
    .expect("workflow import")
}

fn assert_import_pass(root: &std::path::Path, material: &Material) -> String {
    let imported = import_with(root, material, &material.traffic.request_receive);
    assert_eq!(imported.import.decision, "pass");
    assert_eq!(imported.workflow.decision, "pass");
    assert_eq!(imported.workflow.request_live_refs.len(), 4);
    imported.import.clearance_ref.clone().expect("clearance stored")
}

fn assert_wrong_receive(root: &std::path::Path, material: &Material, wrong_request_receive: &preserves::IOValue) {
    let workflow = import_with(root, material, wrong_request_receive);
    assert_eq!(workflow.import.decision, "pass");
    assert_eq!(workflow.workflow.decision, "deny");
    assert!(
        workflow
            .workflow
            .diagnostics
            .iter()
            .any(|value| value.contains("remote-clearance-live-request-receive-not-receive"))
    );
    assert!(
        workflow
            .workflow
            .diagnostics
            .iter()
            .any(|value| value == "remote-clearance-live-request-receive-wrong-envelope")
    );
    assert!(
        workflow
            .workflow
            .diagnostics
            .iter()
            .any(|value| value == "remote-clearance-live-request-receive-wrong-ingress")
    );
}
