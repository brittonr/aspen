//! Grant token, proofset, admission, UCAN, and claim-authority bytes.

#![cfg(test)]

use molten_capabilities_shell::*;

use super::*;

/// The claim-authority facade, named for the records it builds.
mod claim {
    pub use molten_capabilities_shell::claim_authority::*;
}

fn token() -> GrantToken {
    GrantToken {
        token_kind: "external-claim-authority".to_string(),
        issuer_ref: r("issuer"),
        holder_ref: r("holder"),
        session_ref: r("session"),
        context_ref: r("context"),
        resource_ref: String::new(),
        ability: "claim:attest".to_string(),
        scope: "class-membership".to_string(),
        attenuation: "attenuated".to_string(),
        caveats: vec!["fresh".to_string()],
        expires_at_tick: 10,
        revoked_refs: Vec::new(),
        policy_refs: rs(&["policy"]),
        resource_refs: rs(&["resource"]),
        delegation_refs: rs(&["delegation"]),
        evidence_refs: rs(&["token-evidence"]),
    }
}

fn proofset(selector_ref: &str) -> GrantProofset {
    GrantProofset {
        holder_ref: r("holder"),
        session_ref: r("session"),
        context_ref: r("context"),
        tokens: vec![GrantToken {
            resource_ref: selector_ref.to_string(),
            ..token()
        }],
        policy_refs: rs(&["policy"]),
        resource_refs: rs(&["resource"]),
        revocation_refs: Vec::new(),
        evidence_refs: rs(&["proofset-evidence"]),
    }
}

fn request(selector_ref: &str, at_tick: u64) -> GrantRequest {
    let mut request = claim::capability_request(claim::RequestInput {
        holder_ref: &r("holder"),
        session_ref: &r("session"),
        context_ref: &r("context"),
        selector_ref,
        claim_kind: "class-membership",
        at_tick,
        policy_refs: &rs(&["policy"]),
        resource_refs: &rs(&["resource"]),
    })
    .expect("capability request");
    request.caveat_context = vec!["fresh".to_string()];
    request
}

fn ucan(checks: UcanVerificationChecks, proof_refs: Vec<String>) -> IoValue {
    molten_capabilities_shell::ucan_verification_receipt(&UcanVerificationInput {
        compact_token_ref: r("compact-token"),
        proofset_ref: r("proofset"),
        proof_refs,
        verification_key_refs: rs(&["key"]),
        caveat_decision_refs: rs(&["caveat"]),
        revocation_fact_refs: rs(&["revocation"]),
        replay_fact_refs: rs(&["replay"]),
        derived_grant_refs: rs(&["grant"]),
        request_ref: r("request"),
        holder_ref: r("holder"),
        session_ref: r("session"),
        context_ref: r("context"),
        resource_ref: r("resource"),
        ability: "publish".to_string(),
        scope: "topic:alerts".to_string(),
        checks,
    })
    .expect("UCAN receipt")
    .value
}

fn selector() -> claim::SubjectSelector {
    claim::SubjectSelector {
        selector_kind: "exact-ref".to_string(),
        selector_value: r("subject"),
        subject_kind: "artifact".to_string(),
        policy_refs: rs(&["selector-policy"]),
        resource_refs: rs(&["selector-resource"]),
        caveats: Vec::new(),
    }
}

fn statement(selector_ref: &str) -> claim::Statement {
    claim::Statement {
        issuer_ref: r("issuer"),
        holder_ref: r("holder"),
        session_ref: r("session"),
        context_ref: r("context"),
        subject_selector_ref: selector_ref.to_string(),
        exact_subject_refs: rs(&["subject"]),
        claim_kind: "class-membership".to_string(),
        claim_value_ref: r("claim-value"),
        evidence_refs: rs(&["claim-evidence"]),
        policy_refs: rs(&["claim-policy"]),
        resource_refs: rs(&["claim-resource"]),
        freshness_ref: r("freshness"),
        revocation_refs: Vec::new(),
        caveats: vec!["evidence-only".to_string()],
    }
}

fn admission_input(selector_ref: &str) -> claim::AdmissionInput {
    assert!(!selector_ref.is_empty());
    let proofset = proofset(selector_ref);
    let capability = molten_capabilities_shell::admit_capability(&proofset, &request(selector_ref, 1))
        .expect("capability admission");
    assert!(capability.value.is_record());
    claim::AdmissionInput {
        selector: selector(),
        claim: statement(selector_ref),
        at_tick: 1,
        capability_admission: Some(capability),
        ucan_verification_refs: rs(&["ucan"]),
        basalt_enforcement_refs: rs(&["basalt"]),
        local_policy_refs: rs(&["policy"]),
        local_resource_refs: rs(&["resource"]),
        freshness_refs: rs(&["freshness"]),
        revocation_refs: rs(&["revocation-clean"]),
        peer_context_refs: rs(&["peer-session"]),
        transport_observation_refs: Vec::new(),
        registry_discovery_refs: Vec::new(),
        local_fixture_grant_refs: Vec::new(),
    }
}

fn claim_cases() -> Vec<(&'static str, IoValue)> {
    let selector_value = claim::subject_selector_value(&selector()).expect("selector");
    let selector_ref = molten_preserves_shell::canonical_hash(&selector_value).expect("selector ref");
    let admission = claim::admit(&admission_input(&selector_ref)).expect("claim admission");
    let mismatch = claim::admit(&admission_input(&r("other-selector"))).expect("mismatched admission");
    let decision = claim::decide_use(&claim::UseInput {
        admission: admission.clone(),
        required_selector_ref: selector_ref.clone(),
        required_claim_kind: "class-membership".to_string(),
        subject_ref: r("subject"),
        subsystem: "release-gate".to_string(),
        policy_refs: rs(&["subsystem-policy"]),
        resource_refs: rs(&["subsystem-resource"]),
        freshness_ref: r("freshness"),
    })
    .expect("use decision");
    let peer = claim::peer_diagnostic(&claim::PeerDiagnosticInput {
        peer_ref: r("peer"),
        bootstrap_ref: Some(r("bootstrap")),
        session_ref: None,
        transport_refs: rs(&["transport"]),
        claim_admission: Some(admission.clone()),
        claim_kind: "class-membership".to_string(),
        selector_ref,
    })
    .expect("peer diagnostic");
    let rows = vec![
        ("claim-selector", selector_value),
        ("claim-statement", claim::value(&statement(&r("selector"))).expect("claim value")),
        ("claim-admission-pass", admission.value),
        ("claim-admission-selector-mismatch", mismatch.value),
        ("claim-use-decision", decision.value),
        ("claim-peer-diagnostic", peer.value),
    ];
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|(_, value)| value.is_record()));
    rows
}

fn cases() -> Vec<(&'static str, IoValue)> {
    let resource = r("resource-ref");
    let token_value = molten_capabilities_shell::capability_token_value(&GrantToken {
        resource_ref: resource.clone(),
        ..token()
    });
    let denied = molten_capabilities_shell::admit_capability(&proofset(&resource), &request(&resource, 11));
    let failing = UcanVerificationChecks {
        holder_matches: false,
        ..UcanVerificationChecks::all_pass()
    };
    let imported = molten_capabilities_shell::imported_token_authority_denial(
        molten_capabilities_shell::ImportedTokenDenialInput {
            token_ref: &r("token"),
            operation: "node-control",
        },
    );
    let mut cases = vec![
        ("capability-token", token_value.expect("token value")),
        (
            "capability-proofset",
            molten_capabilities_shell::capability_proofset_value(&proofset(&resource)).expect("proofset"),
        ),
        ("capability-admission-deny", denied.expect("denied admission").value),
        ("ucan-pass", ucan(UcanVerificationChecks::all_pass(), rs(&["proof"]))),
        ("ucan-deny", ucan(failing, Vec::new())),
        ("imported-token-denial", imported.expect("imported denial").value),
    ];
    cases.extend(claim_cases());
    assert!(!resource.is_empty());
    assert_eq!(cases.len(), EXPECTED.len());
    cases
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn records_keep_pre_extraction_identities() {
    super::check(cases(), EXPECTED);
}

const EXPECTED: &[(&str, &str)] = &[
    ("capability-token", "blake3:3cb411863088176956013eec16ace0ee9ef307414bf108dc241695da70af6981"),
    ("capability-proofset", "blake3:7a1dd57e93791fb0e1428ad681e4d162d4e7c1763e19b50b99f2826e445dbe60"),
    (
        "capability-admission-deny",
        "blake3:769e09d6805143d9601402bdb487d5f56dc8acc3e107f20837aadbd31113a0b5",
    ),
    ("ucan-pass", "blake3:b16adf292edf7f3610b74f0fec84a9e77cc5c43be9b2e2ce28d1f7df4143016f"),
    ("ucan-deny", "blake3:d627b76e4a26417ae530deb2a9098555d799df5c689b443c4c2b1f7ed5faf1d3"),
    ("imported-token-denial", "blake3:dc2787687e8104bf369744e163ab3f53f9ab08321ab8e426f3313b4bcaa12c67"),
    ("claim-selector", "blake3:26924f3257b86d7eda89be4ddc68f902872361f6069e087e841878965a2ea47d"),
    ("claim-statement", "blake3:55782d1dc39be8a659c26782e02a48417198d46818a9825615abe84e251f6232"),
    ("claim-admission-pass", "blake3:c3057a0106ee1b40cf22eb5c60542200c6aefddb0797c81538f614ca98e856c5"),
    (
        "claim-admission-selector-mismatch",
        "blake3:bfcffcf5c796f07309aa69201a378339b391ac68772310ff0f3d7bb8fecc1e91",
    ),
    ("claim-use-decision", "blake3:a6b38b761c6a143acddb1f316214d0c6efc00084d43b36b06e1c2eb5d5533e86"),
    ("claim-peer-diagnostic", "blake3:75f5ea09f832e7c264a925976d3bd27aa89bc73b97a0201eef385c70c406cb9c"),
];
