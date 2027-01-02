//! Missing-authority ingress and peer ticket admission tests.

#[test]
fn control_ingress_denies_missing_authority_before_enqueue() {
    let root = super::super::services::fixtures::temp_dir("node-control-ingress-deny");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:ingress-deny",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let request = super::super::super::lifecycle::running::status_request().expect("status request");
    let peer_bootstrap_refs = vec![
        super::super::super::store::storage::local_ref("peer-bootstrap", crate::codec::FieldLabel("peer:operator"))
            .expect("bootstrap ref"),
    ];
    let policy_refs = vec![
        super::super::super::store::storage::local_ref("node-control-policy", crate::codec::FieldLabel("ingress-deny"))
            .expect("policy ref"),
    ];
    let resource_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-resource",
            crate::codec::FieldLabel("ingress-deny"),
        )
        .expect("resource ref"),
    ];
    let envelope = super::super::super::stamping::ingresses::control_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &request.value,
            from_peer: "peer:operator",
            to_node: "node:ingress-deny",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: &peer_bootstrap_refs,
            authority_refs: &[],
            policy_refs: &policy_refs,
            resource_refs: &resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("missing authority envelope");
    super::super::super::checks::delivery::publish_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressPublishInput {
            state_root: &root,
            envelope_value: &envelope.value,
        },
    )
    .expect("publish denied ingress");
    let delivered = super::super::super::checks::delivery::deliver_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressDeliverInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            envelope_ref: &envelope.envelope_ref,
        },
    )
    .expect("deliver denied ingress");
    assert!(!delivered.has_enqueued);
    let receipt_text = crate::codec::to_text(&delivered.ingress_receipt_value).expect("receipt text");
    assert!(receipt_text.contains("authority refs missing"));
    assert!(
        super::super::super::store::leases::next_pending_control_request(&root)
            .expect("pending request scan")
            .is_none()
    );
}

struct PeerDelivery<'a> {
    root: &'a std::path::Path,
    request_value: &'a preserves::IOValue,
    from_peer: &'a str,
    to_node: &'a str,
    peer_bootstrap_refs: &'a [String],
    authority_refs: &'a [String],
    policy_refs: &'a [String],
    resource_refs: &'a [String],
    is_expected_enqueued: bool,
    expected_note: Option<&'a str>,
}

fn assert_peer_delivery(input: PeerDelivery<'_>) {
    let envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: input.request_value,
            from_peer: input.from_peer,
            to_node: input.to_node,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: input.peer_bootstrap_refs,
            authority_refs: input.authority_refs,
            policy_refs: input.policy_refs,
            resource_refs: input.resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("live envelope");
    super::super::super::checks::delivery::publish_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressPublishInput {
            state_root: input.root,
            envelope_value: &envelope.value,
        },
    )
    .expect("publish envelope");
    let delivered = super::super::super::checks::delivery::deliver_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressDeliverInput {
            state_root: input.root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            envelope_ref: &envelope.envelope_ref,
        },
    )
    .expect("deliver envelope");
    assert_eq!(delivered.has_enqueued, input.is_expected_enqueued);
    if let Some(expected_note) = input.expected_note {
        let receipt_text = crate::codec::to_text(&delivered.ingress_receipt_value).expect("receipt text");
        assert!(receipt_text.contains(expected_note));
    }
}

#[test]
fn control_live_peer_ticket_admission_gates_bootstrap() {
    let root = super::super::services::fixtures::temp_dir("node-control-live-peer-ticket");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:live-ticket",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let policy_refs = vec![
        super::super::super::store::storage::local_ref("node-control-policy", crate::codec::FieldLabel("live-ticket"))
            .expect("policy ref"),
    ];
    let resource_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-resource",
            crate::codec::FieldLabel("live-ticket"),
        )
        .expect("resource ref"),
    ];
    let peer_bootstrap_refs = super::super::test_live_peer_bootstrap_refs(
        &root,
        super::super::LivePeerSpec {
            peer_id: "peer:ticket",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        },
        &policy_refs,
    )
    .expect("peer admission ref");
    let authority_refs = super::super::test_live_authority_refs(
        &root,
        super::super::LiveAuthoritySpec {
            peer_id: "peer:ticket",
            node_id: "node:live-ticket",
            operation: "status",
        },
        &policy_refs,
    )
    .expect("authority grant ref");
    let request_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })
    .expect("status request");
    assert_peer_delivery(PeerDelivery {
        root: &root,
        request_value: &request_value,
        from_peer: "peer:ticket",
        to_node: "node:live-ticket",
        peer_bootstrap_refs: &peer_bootstrap_refs,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        is_expected_enqueued: true,
        expected_note: None,
    });
    assert_peer_delivery(PeerDelivery {
        root: &root,
        request_value: &request_value,
        from_peer: "peer:other-ticket",
        to_node: "node:live-ticket",
        peer_bootstrap_refs: &peer_bootstrap_refs,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        is_expected_enqueued: false,
        expected_note: Some("peer peer:ticket does not match peer:other-ticket"),
    });
}
