//! Facade tests: the kernel's peer decisions reach `IOValue` callers with their text, identities,
//! and `Failure` classes intact.

use super::*;

type IoValue = preserves::IOValue;

/// Session and handoff authority denials the kernel parity tests pin (capture commit `493563368`).
const PINNED_SESSION_DENIAL_REF: &str = "blake3:0b81643512b340d7397dee91a5dc44a6956f32dffe41e143d6f15879fd8970fc";
const PINNED_BUNDLE_DENIAL_REF: &str = "blake3:79489d40e19ce35365a54e91b62bb7de786874f13a0b237823c20464c83df0d3";

fn test_ref(label: &str) -> String {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("peer-parity-ref", vec![
        molten_preserves_shell::string(label),
    ]))
    .expect("test ref")
}

fn features() -> FeatureVector {
    FeatureVector {
        runtime_versions: vec!["molten-runtime-v1".to_string()],
        registry_protocols: vec!["registry-v1".to_string()],
        schema_identities: vec!["schema-identity-v1".to_string()],
        preserves_boundaries: vec!["preserves-boundary-v1".to_string()],
        handler_profiles: vec!["native".to_string()],
        transports: vec!["iroh-gossip".to_string()],
        replay: true,
    }
}

fn handshake(name: &str, features: &FeatureVector, joins: &[JoinRequest]) -> IoValue {
    handshake_value(&HandshakeValueInput {
        node_id: name,
        identity_ref: &test_ref(name),
        endpoint_id: &format!("iroh:{name}"),
        molten_version: "0.1.0",
        features,
        requested_joins: joins,
        capability_offers: &[],
        resource_limits: &ResourceLimits {
            max_inflight: 1,
            max_bytes: 2,
            max_topics: 3,
            max_jobs: 4,
        },
        policy_refs: &[],
        receipt_refs: &[],
    })
    .expect("handshake")
}

fn text(value: &IoValue) -> String {
    molten_preserves_shell::to_text(value).expect("receipt text")
}

#[test]
fn downgrade_receipt_text_names_the_downgrade_and_offer_boundary() {
    let mut legacy = features();
    legacy.preserves_boundaries = vec!["legacy-preserves".to_string()];
    let join = JoinRequest {
        kind: "docs-namespace".to_string(),
        target: "docs:private".to_string(),
        required_capability: "join:docs".to_string(),
    };
    let local = handshake("local", &features(), &[]);
    let remote = handshake("remote", &legacy, &[join]);
    let agreement = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect("negotiate");
    assert_eq!(agreement.decision, "fail");
    let receipt = text(&agreement.receipt_value);
    assert!(receipt.contains("unsafe-downgrade"));
    assert!(receipt.contains("capability-offers-not-authority"));
    assert_eq!(
        agreement.receipt_ref,
        molten_preserves_shell::canonical_hash(&agreement.receipt_value).expect("hash")
    );
    assert_eq!(agreement.agreement_ref, molten_preserves_shell::canonical_hash(&agreement.value).expect("hash"));
}

#[test]
fn parsed_handshake_keeps_the_callers_value() {
    let local = handshake("local", &features(), &[]);
    let parsed = parse_handshake(&local).expect("parse");
    assert_eq!(parsed.value, local);
    assert_eq!(parsed.handshake_ref, molten_preserves_shell::canonical_hash(&local).expect("hash"));
}

#[test]
fn facade_denials_keep_the_invalid_harness_class_and_message() {
    let error = parse_handshake(&molten_preserves_shell::record("peer-handshake-v0", Vec::new())).expect_err("label");
    assert!(matches!(error, molten_node_host::error::Failure::InvalidHarness(_)));
    assert_eq!(error.to_string(), "invalid harness artifact: expected <peer-handshake-v1 ...>");
    let error = record_as_authority_denial(SessionDenialRequest {
        session_ref: "blake3:00",
        operation: "publish",
    })
    .expect_err("ref");
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:00"
    );
}

#[test]
fn transition_receipt_text_binds_state_event_and_guards() {
    let bootstrap_ref = test_ref("bootstrap");
    let prior = Record {
        peer_ref: test_ref("peer"),
        session_ref: test_ref("session"),
        topic: "node-control".to_string(),
        state: StateKind::Negotiated,
        bootstrap_refs: vec![bootstrap_ref.clone()],
        capability_refs: Vec::new(),
        authority_refs: Vec::new(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        diagnostics: Vec::new(),
    };
    let receipt = apply_transition(&TransitionInput {
        prior,
        event: EventKind::Admit,
        target: StateKind::Admitted,
        observed_topic: "node-control".to_string(),
        at_tick: 4,
        required_bootstrap_ref: Some(bootstrap_ref.clone()),
        required_authority_ref: None,
        required_recovery_ref: None,
        revocation_ref: None,
    })
    .expect("admission");
    let text = text(&receipt.value);
    assert!(text.contains("prior-state"));
    assert!(text.contains("admit"));
    assert!(text.contains(&bootstrap_ref));
    assert!(text.contains("reviewed-transition-table"));
}

#[test]
fn facade_values_hash_to_the_pinned_kernel_refs() {
    let session_ref = test_ref("session");
    let denial = record_as_authority_denial(SessionDenialRequest {
        session_ref: &session_ref,
        operation: "publish",
    })
    .expect("denial");
    assert_eq!(denial.receipt_ref, PINNED_SESSION_DENIAL_REF);
    assert_eq!(molten_preserves_shell::canonical_hash(&denial.value).expect("hash"), PINNED_SESSION_DENIAL_REF);
    let bundle_ref = test_ref("bundle");
    let bundle = handoff::as_authority_denial(handoff::BundleDenialRequest {
        bundle_ref: &bundle_ref,
        operation: "retention-delete",
    })
    .expect("bundle denial");
    assert_eq!(bundle.receipt_ref, PINNED_BUNDLE_DENIAL_REF);
    assert_eq!(molten_preserves_shell::canonical_hash(&bundle.value).expect("hash"), PINNED_BUNDLE_DENIAL_REF);
}
