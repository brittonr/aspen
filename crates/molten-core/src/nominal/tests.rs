use super::*;

const HASH: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn authority_set() -> AuthorityReferenceSet {
    AuthorityReferenceSet {
        holder: PrincipalRef::new("principal-a").expect("principal"),
        session: SessionRef::new("session-a").expect("session"),
        context: AuthorityContextRef::new("context-a").expect("context"),
        delegation: DelegationRef::new(HASH).expect("delegation"),
        revocation: RevocationRef::new(HASH).expect("revocation"),
        key: KeyRef::new(HASH).expect("key"),
        policy: PolicyRef::new(HASH).expect("policy"),
        resource: ResourceRef::new(HASH).expect("resource"),
        evidence: EvidenceRef::new(HASH).expect("evidence"),
    }
}

// r[verify molten.authority.nominal_references.types.same_domain]
#[test]
fn same_domain_values_are_admitted_and_accessible() {
    let session = SessionRef::new("session-a").expect("session");
    assert_eq!(session.as_str(), "session-a");
    assert_eq!(session.domain(), "session");
    assert_eq!(require_session(&session), &session);
}

#[test]
fn entity_construction_rejects_empty_oversized_and_noncanonical_values() {
    assert!(matches!(SessionRef::new(""), Err(ReferenceError::Empty { .. })));
    assert!(matches!(SessionRef::new("a".repeat(MAX_ENTITY_REF_BYTES + 1)), Err(ReferenceError::TooLong { .. })));
    assert!(matches!(SessionRef::new("Session A"), Err(ReferenceError::InvalidSpelling { .. })));
}

#[test]
fn canonical_construction_rejects_algorithm_length_and_spelling_drift() {
    assert!(matches!(PolicyRef::new("sha256:aaaa"), Err(ReferenceError::UnsupportedAlgorithm { .. })));
    assert!(matches!(PolicyRef::new("blake3:aa"), Err(ReferenceError::WrongDigestLength { .. })));
    let uppercase = format!("blake3:{}", "A".repeat(BLAKE3_HEX_BYTES));
    assert!(matches!(PolicyRef::new(uppercase), Err(ReferenceError::InvalidSpelling { .. })));
}

// r[verify molten.authority.nominal_references.wire_boundary.valid]
#[test]
fn wire_admission_preserves_exact_external_text() {
    let AdmittedReference::Artifact(admitted) = admit_reference(ReferenceRole::Artifact, HASH).expect("artifact")
    else {
        panic!("wrong admitted role")
    };
    assert_eq!(admitted.as_str().as_bytes(), HASH.as_bytes());
}

// r[verify molten.authority.nominal_references.wire_boundary.invalid]
#[test]
fn wire_admission_rejects_unknown_roles_and_role_grammar_mismatch() {
    assert!(matches!(ReferenceRole::parse("transport-ticket"), Err(ReferenceError::UnknownRole { .. })));
    assert!(matches!(
        admit_reference(ReferenceRole::Evidence, "policy-a"),
        Err(ReferenceError::UnsupportedAlgorithm { .. })
    ));
}

#[test]
fn valid_reference_possession_does_not_bypass_authority_policy() {
    let supplied = authority_set();
    let allowed = AuthorityState {
        is_policy_allowed: true,
        is_expired: false,
        is_revoked: false,
    };
    assert_eq!(
        decide_authority(&supplied, &supplied, AuthorityState {
            is_policy_allowed: false,
            is_expired: false,
            is_revoked: false,
        }),
        AuthorityDecision::Deny
    );
    assert_eq!(
        decide_authority(&supplied, &supplied, AuthorityState {
            is_policy_allowed: true,
            is_expired: true,
            is_revoked: false,
        }),
        AuthorityDecision::Deny
    );
    assert_eq!(
        decide_authority(&supplied, &supplied, AuthorityState {
            is_policy_allowed: true,
            is_expired: false,
            is_revoked: true,
        }),
        AuthorityDecision::Deny
    );
    assert_eq!(decide_authority(&supplied, &supplied, allowed), AuthorityDecision::Allow);
}

#[test]
fn exact_authority_roles_fail_closed_on_holder_session_and_policy_drift() {
    let expected = authority_set();
    let allowed = AuthorityState {
        is_policy_allowed: true,
        is_expired: false,
        is_revoked: false,
    };
    let mut supplied = expected.clone();
    supplied.holder = PrincipalRef::new("principal-b").expect("principal");
    assert_eq!(decide_authority(&supplied, &expected, allowed), AuthorityDecision::Deny);
    supplied = expected.clone();
    supplied.session = SessionRef::new("session-b").expect("session");
    assert_eq!(decide_authority(&supplied, &expected, allowed), AuthorityDecision::Deny);
    supplied = expected.clone();
    supplied.policy =
        PolicyRef::new("blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").expect("policy");
    assert_eq!(decide_authority(&supplied, &expected, allowed), AuthorityDecision::Deny);
}

// r[verify molten.authority.nominal_references.artifact_core.distinct]
#[test]
fn artifact_evidence_operation_and_receipt_roles_remain_distinct() {
    let links = ArtifactReferenceSet {
        artifact: ArtifactRef::new(HASH).expect("artifact"),
        evidence: EvidenceRef::new(HASH).expect("evidence"),
        operation: OperationRef::new("operation-a").expect("operation"),
        receipt: ReceiptRef::new(HASH).expect("receipt"),
    };
    assert_eq!(links.artifact.as_str(), links.evidence.as_str());
    assert_eq!(links.artifact.domain(), "artifact");
    assert_eq!(links.evidence.domain(), "evidence");
    assert_eq!(links.receipt.domain(), "receipt");
}

// r[verify molten.authority.nominal_references.evidence_core.replay]
#[test]
fn historical_replay_never_mints_current_authority() {
    let historical = HistoricalReferenceSet {
        artifact: ArtifactRef::new(HASH).expect("artifact"),
        evidence: EvidenceRef::new(HASH).expect("evidence"),
        receipt: ReceiptRef::new(HASH).expect("receipt"),
        current_authority: false,
    };
    assert!(historical_replay_is_evidence_only(&historical));
}
