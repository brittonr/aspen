//! Downstream claim use binds the admitted claim kind structurally: the required kind must equal
//! the `<scope ...>` field of an `authority-claim-admission-v1` record. The previous check searched
//! the admission's text rendering for the required kind, which admitted any substring of any
//! rendered token and missed kinds the text syntax escapes.

use super::*;

fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

fn refs(label: &str) -> Vec<String> {
    vec![local_ref(label)]
}

fn selector() -> SubjectSelector {
    SubjectSelector {
        selector_kind: molten_capability_authority_core::credential::claim::SELECTOR_EXACT_REF.to_string(),
        selector_value: local_ref("subject"),
        subject_kind: "artifact".to_string(),
        policy_refs: refs("selector-policy"),
        resource_refs: refs("selector-resource"),
        caveats: Vec::new(),
    }
}

struct CapabilityAdmissionSpec<'a> {
    selector_ref: &'a str,
    claim_kind: &'a str,
}

fn capability_admission(spec: CapabilityAdmissionSpec<'_>) -> crate::CapabilityAdmissionReceipt {
    let CapabilityAdmissionSpec {
        selector_ref,
        claim_kind,
    } = spec;
    assert!(!selector_ref.is_empty());
    assert!(!claim_kind.is_empty());
    let token = crate::GrantToken {
        token_kind: molten_capability_authority_core::credential::claim::CLAIM_TOKEN_KIND.to_string(),
        issuer_ref: local_ref("issuer"),
        holder_ref: local_ref("holder"),
        session_ref: local_ref("session"),
        context_ref: local_ref("context"),
        resource_ref: selector_ref.to_string(),
        ability: molten_capability_authority_core::credential::claim::CLAIM_ATTEST_ABILITY.to_string(),
        scope: claim_kind.to_string(),
        attenuation: "selector-exact".to_string(),
        caveats: Vec::new(),
        expires_at_tick: 10,
        revoked_refs: Vec::new(),
        policy_refs: refs("local-policy"),
        resource_refs: refs("local-resource"),
        delegation_refs: refs("delegation"),
        evidence_refs: refs("token-evidence"),
    };
    let proofset = crate::GrantProofset {
        holder_ref: local_ref("holder"),
        session_ref: local_ref("session"),
        context_ref: local_ref("context"),
        tokens: vec![token],
        policy_refs: refs("local-policy"),
        resource_refs: refs("local-resource"),
        revocation_refs: Vec::new(),
        evidence_refs: refs("proofset-evidence"),
    };
    let request = capability_request(RequestInput {
        holder_ref: &local_ref("holder"),
        session_ref: &local_ref("session"),
        context_ref: &local_ref("context"),
        selector_ref,
        claim_kind,
        at_tick: 1,
        policy_refs: &refs("local-policy"),
        resource_refs: &refs("local-resource"),
    })
    .expect("request");
    crate::admit_capability(&proofset, &request).expect("capability admission")
}

/// A passing admission of `claim_kind` for the exact test selector.
fn admitted(claim_kind: &str) -> Admission {
    let selector = selector();
    let selector_ref = molten_preserves_shell::canonical_hash(&subject_selector_value(&selector).expect("selector"))
        .expect("selector ref");
    let claim = Statement {
        issuer_ref: local_ref("issuer"),
        holder_ref: local_ref("holder"),
        session_ref: local_ref("session"),
        context_ref: local_ref("context"),
        subject_selector_ref: selector_ref.clone(),
        exact_subject_refs: refs("subject"),
        claim_kind: claim_kind.to_string(),
        claim_value_ref: local_ref("claim-value"),
        evidence_refs: refs("claim-evidence"),
        policy_refs: refs("claim-policy"),
        resource_refs: refs("claim-resource"),
        freshness_ref: local_ref("freshness"),
        revocation_refs: Vec::new(),
        caveats: vec!["evidence-only".to_string()],
    };
    let admission = admit(&AdmissionInput {
        selector,
        claim,
        at_tick: 1,
        capability_admission: Some(capability_admission(CapabilityAdmissionSpec {
            selector_ref: &selector_ref,
            claim_kind,
        })),
        ucan_verification_refs: refs("ucan"),
        basalt_enforcement_refs: refs("basalt"),
        local_policy_refs: refs("local-policy"),
        local_resource_refs: refs("local-resource"),
        freshness_refs: refs("freshness"),
        revocation_refs: Vec::new(),
        peer_context_refs: Vec::new(),
        transport_observation_refs: Vec::new(),
        registry_discovery_refs: Vec::new(),
        local_fixture_grant_refs: Vec::new(),
    })
    .expect("claim admission");
    assert_eq!(admission.decision, molten_capability_authority_core::credential::claim::DECISION_PASS);
    assert_eq!(admission.selector_ref, selector_ref);
    admission
}

fn use_diagnostics(admission: &Admission, required_claim_kind: &str) -> Vec<String> {
    decide_use(&UseInput {
        admission: admission.clone(),
        required_selector_ref: admission.selector_ref.clone(),
        required_claim_kind: required_claim_kind.to_string(),
        subject_ref: local_ref("subject"),
        subsystem: "release-gate".to_string(),
        policy_refs: refs("subsystem-policy"),
        resource_refs: refs("subsystem-resource"),
        freshness_ref: local_ref("freshness"),
    })
    .expect("use decision")
    .diagnostics
}

fn is_kind_mismatch(admission: &Admission, required_claim_kind: &str) -> bool {
    use_diagnostics(admission, required_claim_kind)
        .iter()
        .any(|diagnostic| diagnostic == "claim-kind-mismatch")
}

/// The previous check, kept as the oracle for the inputs where both must agree.
fn text_scan_matches(admission: &Admission, required_claim_kind: &str) -> bool {
    molten_preserves_shell::to_text(&admission.value)
        .expect("admission text")
        .contains(required_claim_kind)
}

// r[verify molten.claim_authority.downstream_consumption]
// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn use_denies_kinds_the_text_scan_admitted_by_substring() {
    let admission = admitted("class-membership");
    assert!(use_diagnostics(&admission, "class-membership").is_empty());
    for required in [
        "class",
        "membership",
        "pass",
        molten_capability_authority_core::credential::claim::CLAIM_ATTEST_ABILITY,
        "authority-claim-admission-v1",
    ] {
        assert!(text_scan_matches(&admission, required), "the text scan admitted {required}");
        assert!(is_kind_mismatch(&admission, required), "structural binding denies {required}");
    }
}

// r[verify molten.claim_authority.downstream_consumption]
#[test]
fn use_admits_kinds_the_text_syntax_escapes() {
    for kind in ["quoted \"kind\"", "back\\slash", "tab\tkind"] {
        let admission = admitted(kind);
        assert!(!text_scan_matches(&admission, kind), "the text scan missed {kind:?}");
        assert!(!is_kind_mismatch(&admission, kind), "structural binding admits {kind:?}");
    }
}

// r[verify molten.claim_authority.downstream_consumption]
#[test]
fn use_denies_a_forged_admission_that_only_mentions_the_kind() {
    let mut forged = admitted("class-membership");
    forged.value =
        molten_preserves_shell::record("authority-claim-admission-v1", vec![molten_preserves_shell::record(
            "scope",
            vec![molten_preserves_shell::string("class-membership")],
        )]);
    assert!(text_scan_matches(&forged, "class-membership"));
    assert!(is_kind_mismatch(&forged, "class-membership"));
}

// r[verify molten.claim_authority.downstream_consumption]
#[hegel::test(test_cases = 24)]
fn use_agrees_with_the_text_scan_on_exact_unescaped_kinds(tc: hegel::TestCase) {
    let kinds = [
        "class-membership",
        "release-channel-attestation",
        "build:provenance",
        "a",
        "z9",
    ];
    let admitted_kind = tc.draw(hegel::generators::sampled_from(kinds.as_slice()));
    let required_kind = tc.draw(hegel::generators::sampled_from(kinds.as_slice()));
    let admission = admitted(admitted_kind);
    let is_exact = admitted_kind == required_kind;
    assert_eq!(!is_kind_mismatch(&admission, required_kind), is_exact);
    if is_exact {
        assert!(text_scan_matches(&admission, required_kind));
    }
}
