//! Authority delegation denial assertions.

fn denied_case_refs(
    root: &std::path::Path,
    case: &super::super::probes::denycases::DenyCase<'_>,
) -> super::super::probes::denycases::DenyCaseRefs {
    let policy_refs = vec![
        super::super::super::store::storage::local_ref("node-control-policy", crate::codec::FieldLabel(case.name))
            .expect("policy ref"),
    ];
    let resource_refs = vec![
        super::super::super::store::storage::local_ref("node-control-resource", crate::codec::FieldLabel(case.name))
            .expect("resource ref"),
    ];
    let peer_bootstrap_refs = super::super::test_live_peer_bootstrap_refs(
        root,
        super::super::LivePeerSpec {
            peer_id: "peer:case",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        },
        &policy_refs,
    )
    .expect("peer admission ref");
    let authority_refs = if let Some(grant_peer) = case.grant_peer {
        let operations = case.grant_operations.iter().map(|operation| (*operation).to_string()).collect::<Vec<_>>();
        let revocation_refs = if case.is_revoked {
            vec![
                super::super::super::store::storage::local_ref(
                    "node-control-revocation",
                    crate::codec::FieldLabel(case.name),
                )
                .expect("revocation ref"),
            ]
        } else {
            Vec::new()
        };
        let grant_value = super::super::super::access::issuance::control_authority_grant_value(
            &super::super::super::vocabulary::offers::ControlAuthorityGrantInput {
                peer_id: grant_peer,
                node_id: case.grant_node,
                operations: &operations,
                target_scope: case.target_scope,
                resource_scope: case.resource_scope,
                epoch: case.epoch,
                expires_at: case.expires_at,
                policy_refs: &policy_refs,
                revocation_refs: &revocation_refs,
                evidence_refs: &[],
            },
        )
        .expect("authority grant value");
        vec![
            super::super::super::access::issuance::import_control_authority_grant(root, &grant_value)
                .expect("import authority grant")
                .grant_ref,
        ]
    } else {
        vec![
            super::super::super::store::storage::local_ref(
                "node-control-authority",
                crate::codec::FieldLabel(case.name),
            )
            .expect("authority ref"),
        ]
    };
    debug_assert!(!peer_bootstrap_refs.is_empty());
    debug_assert!(!authority_refs.is_empty());
    super::super::probes::denycases::DenyCaseRefs {
        policy_refs,
        resource_refs,
        peer_bootstrap_refs,
        authority_refs,
    }
}

fn assert_denied_case(case: &super::super::probes::denycases::DenyCase<'_>) {
    let root = super::super::services::fixtures::temp_dir(&format!("node-control-live-authority-{}", case.name));
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:live-authority",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let refs = denied_case_refs(&root, case);
    let request_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: case.target_ref,
        payload_ref: None,
        authority_refs: &refs.authority_refs,
        policy_refs: &refs.policy_refs,
        resource_refs: &refs.resource_refs,
        evidence_refs: &[],
    })
    .expect("status request");
    let envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value: &request_value,
            from_peer: "peer:case",
            to_node: "node:live-authority",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: case.sequence,
            peer_bootstrap_refs: &refs.peer_bootstrap_refs,
            authority_refs: &refs.authority_refs,
            policy_refs: &refs.policy_refs,
            resource_refs: &refs.resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("live envelope");
    super::super::super::checks::delivery::publish_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressPublishInput {
            state_root: &root,
            envelope_value: &envelope.value,
        },
    )
    .expect("publish live envelope");
    let delivered = super::super::super::checks::delivery::deliver_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressDeliverInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            envelope_ref: &envelope.envelope_ref,
        },
    )
    .expect("deliver live envelope");
    assert!(!delivered.has_enqueued, "{} enqueued", case.name);
    let receipt_text = crate::codec::to_text(&delivered.ingress_receipt_value).expect("receipt text");
    assert!(receipt_text.contains(case.expected), "{} receipt: {receipt_text}", case.name);
    assert!(
        super::super::super::store::leases::next_pending_control_request(&root)
            .expect("pending request scan")
            .is_none()
    );
}

#[test]
fn control_live_authority_delegation_fails_closed() {
    for case in super::super::probes::denycases::DENY_CASES {
        assert_denied_case(case);
    }
}

#[test]
fn control_live_transport_receipts_do_not_bootstrap_or_authorize() {
    let root = super::super::services::fixtures::temp_dir("node-control-live-transport-is-not-authority");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:transport-proof",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let policy_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-policy",
            crate::codec::FieldLabel("transport-proof"),
        )
        .expect("policy ref"),
    ];
    let resource_refs = vec![
        super::super::super::store::storage::local_ref(
            "node-control-resource",
            crate::codec::FieldLabel("transport-proof"),
        )
        .expect("resource ref"),
    ];
    let valid_authority_refs = super::super::test_live_authority_refs(
        &root,
        super::super::LiveAuthoritySpec {
            peer_id: "peer:transport",
            node_id: "node:transport-proof",
            operation: "status",
        },
        &policy_refs,
    )
    .expect("authority grant ref");
    let transport_ref =
        super::super::probes::transport_receipt_ref(&root, &policy_refs, &resource_refs, &valid_authority_refs);

    super::super::probes::assert_transport_ref_does_not_bootstrap(
        &root,
        &policy_refs,
        &resource_refs,
        &valid_authority_refs,
        &transport_ref,
    );
    super::super::probes::assert_transport_ref_does_not_authorize(&root, &policy_refs, &resource_refs, &transport_ref);
}
