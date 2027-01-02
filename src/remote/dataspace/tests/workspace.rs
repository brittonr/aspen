use super::*;

#[test]
fn stale_bootstrap_or_missing_capability_evidence_denies_before_side_effects() {
    let root = temp_dir("remote-dataspace-negative-admission");
    let capability_ref = fake_ref("capability-required");
    let bootstrap_ref = fake_ref("bootstrap-required");
    let envelope = build_envelope(
        EnvelopeInput {
            from_peer: "peer:a".to_owned(),
            from_actor: "producer".to_owned(),
            to_peer: "peer:b".to_owned(),
            topic: "services".to_owned(),
            operation: Operation::Assert,
            payload: record("service-ready", vec![string("db")]),
            content_refs: Vec::new(),
            capability_refs: vec![capability_ref.clone()],
            evidence_refs: vec![bootstrap_ref.clone()],
        },
        None,
    )
    .expect("envelope");
    publish_local_gossip(&root, &envelope, "peer:a", None).expect("publish");
    let delivery = deliver_local_gossip(&root, LocalGossipDelivery {
        topic: "services",
        envelope_ref: &envelope.envelope_ref,
        receiver_peer: "peer:b",
    })
    .expect("deliver");
    let mut stale_bootstrap = evidence_fixture();
    stale_bootstrap.capability_refs = vec![capability_ref.clone()];
    let stale = admit_and_apply_delivered_envelope(&mut RuntimeState::new(1), &delivery, &stale_bootstrap)
        .expect_err("missing declared bootstrap evidence denies");
    assert!(stale.to_string().contains("evidence ref"));
    let mut missing_capability = evidence_fixture();
    missing_capability.peer_bootstrap_refs = vec![bootstrap_ref];
    let denied = admit_and_apply_delivered_envelope(&mut RuntimeState::new(1), &delivery, &missing_capability)
        .expect_err("missing declared capability evidence denies");
    assert!(denied.to_string().contains("capability evidence"));
}

pub(super) fn evidence_fixture() -> DeliveryEvidence {
    DeliveryEvidence {
        peer_bootstrap_refs: vec![fake_ref("bootstrap")],
        capability_refs: vec![fake_ref("capability")],
        policy_refs: vec![fake_ref("policy")],
        resource_refs: vec![fake_ref("resource")],
        authority_refs: vec![fake_ref("authority")],
    }
}

pub(super) fn fake_ref(label: &str) -> String {
    let value = record("fake-ref", vec![string(label)]);
    crate::codec::canonical_hash(&value).expect("fake ref")
}

pub(super) fn fake_ref_value(label: &str) -> IoValue {
    record("fake-ref-value", vec![string(label)])
}

pub(super) fn mismatched_idempotency_receipt(root: &Path) -> IoValue {
    const MISMATCH_SEQUENCE: u64 = 1;
    let store_root = root.join("mismatched-idempotency");
    let scope = crate::dedupe::remote_topic_scope_ref(crate::dedupe::RemoteTopicScope {
        topic: "other-services",
        consumer_peer: "peer:b",
    })
    .expect("mismatch scope");
    let policy_refs = vec![fake_ref("mismatch-policy")];
    let evidence_refs = vec![fake_ref("mismatch-evidence")];
    let result_ref = fake_ref("mismatch-result");
    let checked = crate::dedupe::check(crate::dedupe::CheckInput {
        root: &store_root,
        scope_profile: crate::dedupe::SCOPE_REMOTE_TOPIC,
        scope_ref: &scope,
        producer: "peer:z/producer",
        consumer: "peer:b",
        sequence: MISMATCH_SEQUENCE,
        intent: "remote-dataspace-assert",
        payload_ref: &fake_ref("mismatch-payload"),
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        semantic_result_ref: Some(&result_ref),
        gap_policy: crate::dedupe::GapPolicy::Deny,
    })
    .expect("mismatched idempotency receipt");
    debug_assert!(!scope.is_empty());
    debug_assert!(!checked.operation.operation_ref.is_empty());
    checked.receipt.value
}

pub(super) fn duplicate_receipt_without_prior(delivery: &Delivery) -> IoValue {
    let scope = crate::dedupe::remote_topic_scope_ref(crate::dedupe::RemoteTopicScope {
        topic: &delivery.envelope.topic,
        consumer_peer: &delivery.envelope.to_peer,
    })
    .expect("delivery scope");
    debug_assert!(!scope.is_empty());
    debug_assert!(!delivery.envelope.operation_ref.is_empty());
    record("delivery-idempotency-receipt-v1", vec![
        string(crate::codec::DELIVERY_IDEMPOTENCY_RECEIPT_SCHEMA),
        record("decision", vec![string("duplicate")]),
        record("operation", vec![string(&delivery.envelope.operation_ref)]),
        record("scope", vec![string(&scope)]),
        record("window", vec![string(fake_ref("missing-prior-window"))]),
        record("prior", vec![record("none", Vec::new())]),
        record("semantic-result", vec![record("none", Vec::new())]),
        record("side-effect", vec![string("suppress")]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("checks", vec![sequence(vec![record("check", vec![
            string("dedup-before-commit"),
            string("pass"),
        ])])]),
    ])
}

pub(super) fn temp_dir(name: &str) -> crate::test_support::ProcessWorkspace {
    crate::test_support::process_workspace(name).expect("create isolated dataspace workspace")
}
