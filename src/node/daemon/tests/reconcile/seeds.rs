//! Reconcile fixtures: seeds, requests, and deliveries.

#[test]
fn control_live_workflow_bundle_reconcile_binds_receiver_evidence() {
    let case = super::super::converge::verdicts::reconcile_case();
    let reconciled = super::super::converge::verdicts::assert_reconcile_pass(&case);
    let denials = super::super::converge::rejections::assert_reconcile_denials(&case);
    let ack = super::super::converge::acceptance::assert_ack_pass(&case, &reconciled, &denials.wrong_envelope);
    super::super::converge::refusals::assert_ack_denials(&case, &denials, &ack);
}

struct ReconcileSeed {
    root: std::path::PathBuf,
    policy_refs: Vec<String>,
    resource_refs: Vec<String>,
    peer_bootstrap_refs: Vec<String>,
    authority_refs: Vec<String>,
}

pub(in super::super) struct ReconcileDelivery {
    pub(in super::super) root: std::path::PathBuf,
    pub(in super::super) request: crate::kernel::ControlRequest,
    pub(in super::super) envelope: super::super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) delivered: super::super::super::vocabulary::transits::ControlIngressDeliver,
    pub(in super::super) queue_value: preserves::IOValue,
    pub(in super::super) control_value: preserves::IOValue,
    pub(in super::super) control_receipt_ref: String,
    pub(in super::super) policy_refs: Vec<String>,
    pub(in super::super) operations: Vec<String>,
}

pub(in super::super) struct ReconcileCase {
    pub(in super::super) delivery: ReconcileDelivery,
    pub(in super::super) exported: super::super::super::vocabulary::artifacts::ControlLiveWorkflowBundleExport,
    pub(in super::super) gated: super::super::super::vocabulary::artifacts::ControlLiveWorkflowBundleGate,
    pub(in super::super) apply_receipt_value: preserves::IOValue,
}

pub(in super::super) struct ReconcileDenials {
    pub(in super::super) missing_receiver:
        super::super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcile,
    pub(in super::super) denied_control: preserves::IOValue,
    pub(in super::super) denied_reconcile:
        super::super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcile,
    pub(in super::super) wrong_envelope: String,
}

pub(in super::super) struct AckPass {
    pub(in super::super) import_root: std::path::PathBuf,
}

pub(in super::super) fn reconcile_expected<'a>(
    operations: &'a [String],
) -> super::super::super::wire::intake::LiveWorkflowBundleExpectedInput<'a> {
    super::super::super::wire::intake::LiveWorkflowBundleExpectedInput {
        expected_node: Some("node:reconcile"),
        expected_topic: Some(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC),
        expected_endpoint: None,
        expected_peer: Some("peer:reconcile"),
        expected_operations: operations,
        expected_target_scope: Some("*"),
        expected_resource_scope: Some("*"),
        as_of_sequence: 1,
        as_of_epoch: 1,
    }
}

fn reconcile_seed() -> ReconcileSeed {
    let root = super::super::services::fixtures::temp_dir("node-control-live-workflow-reconcile");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:reconcile",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let policy_refs = vec![
        super::super::super::store::storage::local_ref("node-control-policy", crate::codec::FieldLabel("reconcile"))
            .expect("policy ref"),
    ];
    let resource_refs = vec![
        super::super::super::store::storage::local_ref("node-control-resource", crate::codec::FieldLabel("reconcile"))
            .expect("resource ref"),
    ];
    let peer_bootstrap_refs = super::super::test_live_peer_bootstrap_refs(
        &root,
        super::super::LivePeerSpec {
            peer_id: "peer:reconcile",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        },
        &policy_refs,
    )
    .expect("peer bootstrap");
    let authority_refs = super::super::test_live_authority_refs(
        &root,
        super::super::LiveAuthoritySpec {
            peer_id: "peer:reconcile",
            node_id: "node:reconcile",
            operation: "status",
        },
        &policy_refs,
    )
    .expect("authority refs");
    debug_assert!(!peer_bootstrap_refs.is_empty());
    debug_assert!(!authority_refs.is_empty());
    ReconcileSeed {
        root,
        policy_refs,
        resource_refs,
        peer_bootstrap_refs,
        authority_refs,
    }
}

fn reconcile_request(seed: &ReconcileSeed) -> (preserves::IOValue, crate::kernel::ControlRequest) {
    let request_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &seed.authority_refs,
        policy_refs: &seed.policy_refs,
        resource_refs: &seed.resource_refs,
        evidence_refs: &[],
    })
    .expect("status request");
    let request = crate::kernel::parse_control_request(&request_value).expect("request");
    (request_value, request)
}

fn deliver_reconcile_envelope(
    seed: &ReconcileSeed,
    request_value: &preserves::IOValue,
) -> (
    super::super::super::vocabulary::transits::ControlIngressEnvelope,
    super::super::super::vocabulary::transits::ControlIngressDeliver,
) {
    let envelope = super::super::super::stamping::ingresses::control_live_ingress_envelope(
        &super::super::super::vocabulary::requests::ControlIngressEnvelopeInput {
            request_value,
            from_peer: "peer:reconcile",
            to_node: "node:reconcile",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            sequence: 1,
            peer_bootstrap_refs: &seed.peer_bootstrap_refs,
            authority_refs: &seed.authority_refs,
            policy_refs: &seed.policy_refs,
            resource_refs: &seed.resource_refs,
            evidence_refs: &[],
        },
    )
    .expect("live envelope");
    super::super::super::checks::delivery::publish_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressPublishInput {
            state_root: &seed.root,
            envelope_value: &envelope.value,
        },
    )
    .expect("publish envelope");
    let delivered = super::super::super::checks::delivery::deliver_control_ingress(
        &super::super::super::vocabulary::requests::ControlIngressDeliverInput {
            state_root: &seed.root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            envelope_ref: &envelope.envelope_ref,
        },
    )
    .expect("deliver envelope");
    assert!(
        delivered.has_enqueued,
        "{}",
        crate::codec::to_text(&delivered.ingress_receipt_value).expect("ingress receipt text")
    );
    debug_assert!(!envelope.envelope_ref.is_empty());
    (envelope, delivered)
}

fn dispatched_reconcile(
    seed: &ReconcileSeed,
    delivered: &super::super::super::vocabulary::transits::ControlIngressDeliver,
) -> (preserves::IOValue, preserves::IOValue, String) {
    super::super::super::lifecycle::submission::run_control_loop(
        &super::super::super::vocabulary::requests::ControlLoopInput {
            state_root: &seed.root,
            max_requests: 1,
        },
    )
    .expect("dispatch request");
    let state_root = crate::node_state::DirectoryRoot::open(&seed.root).expect("open node state root");
    let queue_value = super::super::super::store::storage::read_preserves(
        &state_root,
        &super::super::super::store::paths::queue_receipt_path(&delivered.request_ref).expect("queue receipt path"),
    )
    .expect("queue receipt");
    let control_value = super::super::super::store::storage::read_preserves(
        &state_root,
        &super::super::super::store::paths::control_outbox_receipt_path(&delivered.request_ref)
            .expect("control receipt path"),
    )
    .expect("control receipt");
    let control = crate::kernel::parse_control_receipt(&control_value).expect("parse control");
    assert_eq!(control.decision, "pass");
    debug_assert!(!control.receipt_ref.is_empty());
    (queue_value, control_value, control.receipt_ref)
}

pub(in super::super) fn reconcile_delivery() -> ReconcileDelivery {
    let seed = reconcile_seed();
    let (request_value, request) = reconcile_request(&seed);
    let (envelope, delivered) = deliver_reconcile_envelope(&seed, &request_value);
    let (queue_value, control_value, control_receipt_ref) = dispatched_reconcile(&seed, &delivered);
    ReconcileDelivery {
        root: seed.root,
        request,
        envelope,
        delivered,
        queue_value,
        control_value,
        control_receipt_ref,
        policy_refs: seed.policy_refs,
        operations: vec!["status".to_string()],
    }
}
