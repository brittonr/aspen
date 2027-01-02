fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(crate) fn fixture(endpoint: &str) -> (super::ExpectedReadiness, super::ReadinessEvidence) {
    fixture_with(endpoint, |_| {})
}

/// The startup source binding the fixture's nodes run on.
pub(crate) fn source_binding() -> String {
    reference("source-binding")
}

#[derive(Clone, Copy)]
pub(crate) struct ProbeBinding<'a> {
    pub(crate) node_id: &'a str,
    pub(crate) key: &'a iroh::SecretKey,
    pub(crate) endpoint: &'a str,
    pub(crate) source_binding_ref: &'a str,
}

/// The fixture as signed by member `binding.node_id` with its probe `binding.key`, running on
/// `binding.source_binding_ref`.
pub(crate) fn fixture_signed_by(binding: ProbeBinding<'_>) -> (super::ExpectedReadiness, super::ReadinessEvidence) {
    signed(binding, |_| {})
}

/// The fixture with its probe state edited before the probe is signed, as a node holding another
/// grant would sign it.
pub(crate) fn fixture_with(
    endpoint: &str,
    edit: impl FnOnce(&mut crate::live_reliability::authority::ProbeState),
) -> (super::ExpectedReadiness, super::ReadinessEvidence) {
    let node_id = format!("node-{endpoint}");
    let key = iroh::SecretKey::from_bytes(&[91; 32]);
    let source_binding_ref = source_binding();
    signed(
        ProbeBinding {
            node_id: &node_id,
            key: &key,
            endpoint,
            source_binding_ref: &source_binding_ref,
        },
        edit,
    )
}

fn signed(
    binding: ProbeBinding<'_>,
    edit: impl FnOnce(&mut crate::live_reliability::authority::ProbeState),
) -> (super::ExpectedReadiness, super::ReadinessEvidence) {
    let challenge = crate::live_reliability::authority::Challenge {
        nonce: [13; 32],
        node_id: binding.node_id.into(),
        endpoint: binding.endpoint.into(),
        source_binding_ref: binding.source_binding_ref.into(),
        startup_ref: reference("startup"),
        health_ref: reference("health"),
    };
    let mut state = crate::live_reliability::authority::ProbeState {
        grant_ref: reference("grant"),
        generation: 3,
        group_ref: reference("group"),
        membership_ref: reference("membership"),
        transport_session_ref: reference("session"),
        bootstrap_ref: reference("bootstrap"),
        ready: true,
    };
    edit(&mut state);
    let signed_probe =
        crate::live_reliability::authority::signed_probe_fixture(binding.key, challenge.clone(), state.clone());
    let expected = super::ExpectedReadiness {
        probe_public_key: binding.key.public().to_string(),
        challenge: challenge.clone(),
        state: state.clone(),
        production: None,
    };
    let proof = super::ReadinessEvidence {
        schema: "molten.experimental-readiness.v1".into(),
        node_id: challenge.node_id,
        endpoint: challenge.endpoint,
        grant_ref: state.grant_ref,
        generation: state.generation,
        source_binding_ref: challenge.source_binding_ref,
        startup_ref: challenge.startup_ref,
        health_ref: challenge.health_ref,
        probe_ref: crate::live_reliability::profile::canonical_ref(&signed_probe).expect("probe ref"),
        signed_probe,
        experimental_ready: true,
        production_admitted: false,
        production_admission_ref: crate::fabric_consistency::raft::production_admission_decision()
            .expect("production decision")
            .receipt_ref,
    };
    debug_assert_eq!(expected.challenge.endpoint, proof.endpoint);
    debug_assert_eq!(expected.state.grant_ref, proof.grant_ref);
    (expected, proof)
}

fn verify(
    expected: super::ExpectedReadiness,
    proof: super::ReadinessEvidence,
) -> Result<(), crate::live_reliability::evidence::Issue> {
    let endpoint = expected.challenge.endpoint.clone();
    super::validate(&[endpoint.clone()].into(), &[(endpoint.clone(), expected)].into(), &[(endpoint, proof)].into())
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn independently_expected_signed_current_readiness_is_evidence_not_authority() {
    let (expected, proof) = fixture("127.0.0.1:9000");
    assert!(!proof.production_admitted);
    assert_eq!(verify(expected, proof), Ok(()));
}

#[test]
fn forged_readiness_and_signed_state_tampering_are_rejected() {
    let (expected, mut proof) = fixture("127.0.0.1:9000");
    proof.signed_probe.signature[0] ^= 1;
    assert!(verify(expected, proof).is_err());
    let (expected, mut proof) = fixture("127.0.0.1:9000");
    proof.signed_probe.state.membership_ref = reference("forged-membership");
    assert!(verify(expected, proof).is_err());
}

#[test]
fn valid_signature_cannot_choose_its_own_nonce_or_key() {
    let (mut expected, proof) = fixture("127.0.0.1:9000");
    expected.challenge.nonce[0] ^= 1;
    assert!(verify(expected, proof).is_err());
    let (mut expected, proof) = fixture("127.0.0.1:9000");
    expected.probe_public_key = iroh::SecretKey::from_bytes(&[92; 32]).public().to_string();
    assert!(verify(expected, proof).is_err());
}

#[test]
fn valid_signature_for_old_generation_startup_or_session_does_not_match_current_admission() {
    let (expected, proof) = fixture("127.0.0.1:9000");
    let mut changed = expected.clone();
    changed.state.generation += 1;
    assert!(verify(changed, proof.clone()).is_err());
    let mut changed = expected.clone();
    changed.challenge.startup_ref = reference("new-startup");
    assert!(verify(changed, proof.clone()).is_err());
    let mut changed = expected;
    changed.state.transport_session_ref = reference("new-session");
    assert!(verify(changed, proof).is_err());
}

#[test]
fn wrapper_endpoint_probe_identity_and_production_promotion_cannot_replace_signed_facts() {
    let (expected, proof) = fixture("127.0.0.1:9000");
    let mut changed = proof.clone();
    changed.endpoint = "127.0.0.1:9001".into();
    assert!(verify(expected.clone(), changed).is_err());
    let mut changed = proof.clone();
    changed.probe_ref = reference("substitute-probe");
    assert!(verify(expected.clone(), changed).is_err());
    let mut changed = proof;
    changed.production_admitted = true;
    assert!(verify(expected, changed).is_err());
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn readiness_proof_must_carry_exactly_the_production_denial() {
    let (expected, proof) = fixture("127.0.0.1:9000");
    let mut rebound = proof.clone();
    rebound.production_admission_ref = reference("substituted-production-decision");
    assert!(verify(expected.clone(), rebound).is_err());
    let mut promoted = proof.clone();
    promoted.production_admitted = true;
    assert!(verify(expected.clone(), promoted).is_err());
    assert_eq!(verify(expected, proof), Ok(()));
}

// r[verify molten.fabric_consistency.production_admission_consumers]
// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn readiness_import_accepts_only_the_admission_its_own_source_rederives_on_the_node_binding() {
    let fixtures = |binding: &str| crate::fabric_consistency::raft::source::tests::fixtures::files_bound_to(binding);
    let (mut expected, mut proof) = fixture("127.0.0.1:9000");
    let node_binding = expected.challenge.source_binding_ref.clone();
    let files = fixtures(&node_binding);
    let source = crate::fabric_consistency::raft::source::VerifiedAdmission::verify(files.clone()).expect("source");
    let pinned = crate::fabric_consistency::raft::source::PinnedProductionAdmission::pin(source, &node_binding)
        .expect("a policy naming the node's binding admits");
    proof.production_admitted = true;
    proof.production_admission_ref = pinned.decision().receipt_ref.clone();
    assert_eq!(super::require_admitted_production(&files, &node_binding, &proof), Ok(()));
    let mut unclaimed = proof.clone();
    unclaimed.production_admitted = false;
    assert!(super::require_admitted_production(&files, &node_binding, &unclaimed).is_err());

    // Without its own source the importer refuses the claim; with it, the claim imports.
    assert!(verify(expected.clone(), proof.clone()).is_err());
    expected.production = Some(files);
    assert_eq!(verify(expected.clone(), proof.clone()), Ok(()));

    // A policy for another runtime admits nothing on this node, so the claim is refused, while the
    // bound denial the node reports in that case still imports.
    let other = crate::fabric_consistency::raft::source::tests::fixtures::upgraded_startup_binding();
    expected.production = Some(fixtures(&other));
    assert!(verify(expected.clone(), proof).is_err());
    let (_, denied) = fixture("127.0.0.1:9000");
    assert_eq!(verify(expected, denied), Ok(()));
}

#[test]
fn all_endpoints_require_independent_admission_and_complete_signed_observation() {
    let (expected, proof) = fixture("127.0.0.1:9000");
    let endpoints = ["127.0.0.1:9000".into(), "127.0.0.1:9001".into()].into();
    assert!(
        super::validate(
            &endpoints,
            &[("127.0.0.1:9000".into(), expected)].into(),
            &[("127.0.0.1:9000".into(), proof)].into()
        )
        .is_err()
    );
}
