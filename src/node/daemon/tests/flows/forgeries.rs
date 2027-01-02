//! Live flow grant forgery and malformed input assertions.

pub(in super::super) fn assert_flow_wrong_grant(case: &super::super::flows::seeding::FlowCase) {
    let wrong_grant_ref = super::super::super::store::storage::local_ref(
        "authority-grant",
        crate::codec::FieldLabel("wrong-live-bundle"),
    )
    .expect("wrong grant ref");
    let wrong_bundle = crate::codec::record("node-control-live-workflow-bundle-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_SCHEMA),
        crate::codec::record("ticket", vec![case.exported.bundle.ticket_value.clone()]),
        crate::codec::record("peer-admission", vec![case.exported.bundle.peer_admission_value.clone()]),
        crate::codec::record("authority-grant", vec![case.exported.bundle.authority_grant_value.clone()]),
        crate::codec::record("receipts", vec![crate::codec::sequence(case.exported.bundle.receipt_values.clone())]),
        crate::codec::record("ticket-ref", vec![crate::codec::string(&case.exported.bundle.ticket_ref)]),
        crate::codec::record("peer-admission-ref", vec![crate::codec::string(
            &case.exported.bundle.peer_admission_ref,
        )]),
        crate::codec::record("authority-grant-ref", vec![crate::codec::string(&wrong_grant_ref)]),
        crate::codec::record("receipt-refs", vec![crate::codec::sequence(
            case.exported.bundle.receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(Vec::<preserves::IOValue>::new())]),
    ]);
    let wrong_verify = super::super::super::flows::verifying::verify_control_live_workflow_bundle(
        &super::super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput {
            bundle_value: &wrong_bundle,
            expected_node: Some("node:live-bundle"),
            expected_topic: Some(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC),
            expected_endpoint: Some(&case.ticket.live_endpoint_id),
            expected_peer: Some("peer:live-bundle"),
            expected_operations: &case.operations,
            expected_target_scope: Some("*"),
            expected_resource_scope: Some("*"),
            as_of_sequence: 2,
            as_of_epoch: 2,
        },
    )
    .expect("wrong grant verify receipt");
    assert_eq!(wrong_verify.decision, "deny");
    assert!(wrong_verify.diagnostics.iter().any(|value| value.contains("authority grant ref mismatch")));
}

fn assert_ref_not_grant(root: &std::path::Path, authority_ref: &str, sequence: u64) {
    let authority_refs = vec![authority_ref.to_string()];
    let request_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &authority_refs,
        policy_refs: &[],
        resource_refs: &[],
        evidence_refs: &[],
    })
    .expect("authority request");
    let envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &request_value,
            from_peer: "peer:live-bundle",
            to_node: "node:live-bundle",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence,
            peer_bootstrap_refs: &[],
            authority_refs: &authority_refs,
            policy_refs: &[],
            resource_refs: &[],
            evidence_refs: &[],
        },
    )
    .expect("authority envelope");
    let state_root = crate::node_state::DirectoryRoot::open(root).expect("open node state root");
    let diagnostics =
        super::super::super::trust::admissibility::live_send_authority_grant_diagnostics(&state_root, &envelope)
            .expect("authority diagnostics");
    assert!(diagnostics.iter().any(|value| value.contains("is not a grant")));
    assert!(diagnostics.iter().any(|value| value.contains("authority delegation missing admitted grant")));
}

pub(in super::super) fn assert_flow_receipts_not_grants(
    case: &super::super::flows::seeding::FlowCase,
    applied: &super::super::super::vocabulary::artifacts::ControlLiveWorkflowBundleApply,
) {
    super::super::super::store::storage::import_artifact(&case.bundle_sender, &case.verified.receipt_value)
        .expect("import verify receipt");
    assert_ref_not_grant(&case.bundle_sender, &case.verified.receipt_ref, 3);
    super::super::super::store::storage::import_artifact(&case.bundle_sender, &case.gated.receipt_value)
        .expect("import gate receipt");
    assert_ref_not_grant(&case.bundle_sender, &case.gated.receipt_ref, 4);
    assert_ref_not_grant(&case.bundle_sender, &applied.receipt_ref, 5);
}

pub(in super::super) fn assert_flow_malformed(case: &super::super::flows::seeding::FlowCase) {
    let root = super::super::flows::seeding::init_flow_root(super::super::RootIdentity {
        label: "node-control-live-workflow-bundle-malformed",
        node_id: "node:live-bundle-malformed",
    });
    let malformed = crate::codec::record("node-control-live-workflow-bundle-v1", vec![crate::codec::string(
        crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_SCHEMA,
    )]);
    assert!(
        super::super::super::wire::intake::import_control_live_workflow_bundle(
            &super::super::super::vocabulary::bundling::ControlLiveWorkflowBundleImportInput {
                state_root: &root,
                bundle_value: &malformed,
                expected_node: Some("node:live-bundle"),
                expected_topic: Some(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC),
                expected_endpoint: Some(&case.ticket.live_endpoint_id),
                expected_peer: Some("peer:live-bundle"),
                expected_operations: &case.operations,
                expected_target_scope: Some("*"),
                expected_resource_scope: Some("*"),
                as_of_sequence: 2,
                as_of_epoch: 2,
            }
        )
        .is_err()
    );
    let malformed_verify = super::super::super::flows::verifying::verify_control_live_workflow_bundle(
        &super::super::super::vocabulary::bundling::ControlLiveWorkflowBundleVerifyInput {
            bundle_value: &malformed,
            expected_node: Some("node:live-bundle"),
            expected_topic: Some(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC),
            expected_endpoint: Some(&case.ticket.live_endpoint_id),
            expected_peer: Some("peer:live-bundle"),
            expected_operations: &case.operations,
            expected_target_scope: Some("*"),
            expected_resource_scope: Some("*"),
            as_of_sequence: 2,
            as_of_epoch: 2,
        },
    )
    .expect("malformed verify receipt");
    assert_eq!(malformed_verify.decision, "deny");
    assert!(malformed_verify.diagnostics.iter().any(|value| value.contains("parse failed")));
    let malformed_gate = super::super::super::flows::verifying::gate_control_live_workflow_bundle(
        &super::super::super::vocabulary::bundling::ControlLiveWorkflowBundleGateInput {
            bundle_value: &malformed,
            verify_receipt_value: Some(&malformed_verify.receipt_value),
            require_verify_receipt: true,
            expected_node: Some("node:live-bundle"),
            expected_topic: Some(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC),
            expected_endpoint: Some(&case.ticket.live_endpoint_id),
            expected_peer: Some("peer:live-bundle"),
            expected_operations: &case.operations,
            expected_target_scope: Some("*"),
            expected_resource_scope: Some("*"),
            as_of_sequence: 2,
            as_of_epoch: 2,
        },
    )
    .expect("malformed gate receipt");
    assert_eq!(malformed_gate.decision, "deny");
    assert!(malformed_gate.diagnostics.iter().any(|value| value.contains("parse failed")));
}
