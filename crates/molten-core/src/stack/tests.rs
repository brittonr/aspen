use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const VALID_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const STALE_REF: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const EVIDENCE_ONLY: &str =
    "evidence-only: no runtime authority, provenance trust, verifier soundness, or deployment trust";
const OVERBROAD: &str = "grants authority to execute runtime effects";
const UNSUPPORTED_SCHEMA: &str = "molten.stack-evidence.member.v2";
const UNKNOWN_VALENCE_ROLE: &str = "valence.stack.role.unknown";
const UNKNOWN_VALENCE_SCHEMA: &str = "valence.stack-provenance.unknown.v1";
const UNKNOWN_VERIFICATION_ROLE: &str = "unknown-verification-role";
const NON_EVIDENCE_ONLY_CLAIM: &str = "compatibility without explicit evidence boundary";
const BASALT_MEMBER_INDEX: usize = 0;
const UCAN_MEMBER_INDEX: usize = 1;
const LAST_REQUIRED_ROLE_INDEX: usize = REQUIRED_ROLE_COUNT - 1;

fn member(role: StackEvidenceRole) -> StackEvidenceMember<'static> {
    StackEvidenceMember {
        role,
        schema: STACK_MEMBER_SCHEMA,
        artifact_ref: VALID_REF,
        verification_role: "manual-review-input",
        non_claims: &[EVIDENCE_ONLY],
    }
}

fn adapter_member(role: StackEvidenceRole) -> StackEvidenceMember<'static> {
    StackEvidenceMember {
        verification_role: expected_verification_role(role),
        non_claims: &[VALENCE_ADAPTER_NON_CLAIM],
        ..member(role)
    }
}

fn complete_members() -> [StackEvidenceMember<'static>; REQUIRED_ROLE_COUNT] {
    [
        member(StackEvidenceRole::Basalt),
        member(StackEvidenceRole::Ucan),
        member(StackEvidenceRole::Trellis),
        member(StackEvidenceRole::Octet),
        member(StackEvidenceRole::Valence),
        member(StackEvidenceRole::Cairn),
        member(StackEvidenceRole::Mantle),
    ]
}

fn complete_adapter_members() -> [StackEvidenceMember<'static>; REQUIRED_ROLE_COUNT] {
    [
        adapter_member(StackEvidenceRole::Basalt),
        adapter_member(StackEvidenceRole::Ucan),
        adapter_member(StackEvidenceRole::Trellis),
        adapter_member(StackEvidenceRole::Octet),
        adapter_member(StackEvidenceRole::Valence),
        adapter_member(StackEvidenceRole::Cairn),
        adapter_member(StackEvidenceRole::Mantle),
    ]
}

#[test]
fn stack_evidence_envelope_accepts_complete_evidence_only_roles() {
    let members = complete_members();
    let summary = validate_stack_evidence_envelope(&StackEvidenceEnvelope { members: &members })
        .expect("complete envelope validates");

    assert_eq!(summary.member_count, REQUIRED_ROLE_COUNT);
    assert!(summary.required_roles_present);
}

#[test]
fn stack_evidence_envelope_rejects_missing_role_stale_ref_and_unsupported_schema() {
    let mut members = complete_members();
    members[BASALT_MEMBER_INDEX].artifact_ref = STALE_REF;
    members[UCAN_MEMBER_INDEX].schema = UNSUPPORTED_SCHEMA;
    let shortened = &members[..LAST_REQUIRED_ROLE_INDEX];

    let issues = validate_stack_evidence_envelope(&StackEvidenceEnvelope { members: shortened })
        .expect_err("invalid envelope fails closed");

    assert!(issues.contains(&StackEvidenceIssue::MalformedArtifactRef(StackEvidenceRole::Basalt)));
    assert!(issues.contains(&StackEvidenceIssue::UnsupportedSchema(StackEvidenceRole::Ucan)));
    assert!(issues.contains(&StackEvidenceIssue::MissingRole(StackEvidenceRole::Mantle)));
}

#[test]
fn stack_evidence_envelope_rejects_overbroad_authority_claims() {
    let mut members = complete_members();
    members[BASALT_MEMBER_INDEX].non_claims = &[OVERBROAD];

    let issues = validate_stack_evidence_envelope(&StackEvidenceEnvelope { members: &members })
        .expect_err("overbroad claim fails closed");

    assert!(issues.contains(&StackEvidenceIssue::MissingEvidenceOnlyNonClaim(StackEvidenceRole::Basalt)));
    assert!(issues.contains(&StackEvidenceIssue::OverbroadClaim(StackEvidenceRole::Basalt)));
}

#[test]
fn valence_stack_adapter_maps_complete_evidence_only_envelope() {
    // r[verify molten.evidence.valence_stack_adapter.fixtures.positive]
    let members = complete_adapter_members();
    let report = validate_valence_stack_adapter(
        &StackEvidenceEnvelope { members: &members },
        default_valence_stack_adapter_rows(),
    )
    .expect("complete adapter fixture validates");

    assert_eq!(report.member_count, REQUIRED_ROLE_COUNT);
    assert_eq!(report.mapped_rows.len(), REQUIRED_ROLE_COUNT);
    assert_eq!(report.supported_claim, VALENCE_ADAPTER_SUPPORTED_CLAIM);
    assert!(report.mapped_rows.iter().any(|row| row.molten_role == StackEvidenceRole::Valence
        && row.valence_role == VALENCE_ROLE_VALENCE
        && row.valence_schema == VALENCE_SCHEMA_VALENCE));
}

#[test]
fn valence_stack_adapter_rejects_member_and_mapping_failures() {
    // r[verify molten.evidence.valence_stack_adapter.fixtures.negative]
    let mut members = complete_adapter_members();
    members[BASALT_MEMBER_INDEX].artifact_ref = STALE_REF;
    members[UCAN_MEMBER_INDEX].verification_role = UNKNOWN_VERIFICATION_ROLE;
    let shortened = &members[..LAST_REQUIRED_ROLE_INDEX];
    let mut rows = default_valence_stack_adapter_rows().to_vec();
    rows[BASALT_MEMBER_INDEX].valence_role = UNKNOWN_VALENCE_ROLE;
    rows[UCAN_MEMBER_INDEX].valence_schema = UNKNOWN_VALENCE_SCHEMA;

    let issues = validate_valence_stack_adapter(&StackEvidenceEnvelope { members: shortened }, &rows)
        .expect_err("invalid adapter fixture fails closed");

    assert!(issues.contains(&ValenceStackAdapterIssue::StackEvidence(StackEvidenceIssue::MalformedArtifactRef(
        StackEvidenceRole::Basalt
    ))));
    assert!(issues.contains(&ValenceStackAdapterIssue::StackEvidence(StackEvidenceIssue::MissingRole(
        StackEvidenceRole::Mantle
    ))));
    assert!(issues.contains(&ValenceStackAdapterIssue::ValenceRoleMismatch(StackEvidenceRole::Basalt)));
    assert!(issues.contains(&ValenceStackAdapterIssue::ValenceSchemaMismatch(StackEvidenceRole::Ucan)));
    assert!(issues.contains(&ValenceStackAdapterIssue::VerificationRoleMismatch(StackEvidenceRole::Ucan)));
}

#[test]
fn valence_stack_adapter_rejects_duplicate_rows_missing_non_claims_and_overclaims() {
    // r[verify molten.evidence.valence_stack_adapter.docs]
    // r[verify molten.evidence.valence_stack_adapter.fixtures.negative]
    let mut members = complete_adapter_members();
    members[BASALT_MEMBER_INDEX].non_claims = &[EVIDENCE_ONLY];
    let mut rows = default_valence_stack_adapter_rows().to_vec();
    rows.push(rows[BASALT_MEMBER_INDEX]);
    rows[UCAN_MEMBER_INDEX].required_non_claim = NON_EVIDENCE_ONLY_CLAIM;
    rows[BASALT_MEMBER_INDEX].required_non_claim = OVERBROAD;

    let issues = validate_valence_stack_adapter(&StackEvidenceEnvelope { members: &members }, &rows)
        .expect_err("non-claims and duplicate rows fail closed");

    assert!(issues.contains(&ValenceStackAdapterIssue::DuplicateValenceRow(StackEvidenceRole::Basalt)));
    assert!(issues.contains(&ValenceStackAdapterIssue::MissingValenceNonClaim(StackEvidenceRole::Basalt)));
    assert!(issues.contains(&ValenceStackAdapterIssue::ValenceAuthorityOverclaim(StackEvidenceRole::Basalt)));
    assert!(issues.contains(&ValenceStackAdapterIssue::MissingValenceNonClaim(StackEvidenceRole::Ucan)));
}

#[test]
fn stack_evidence_refs_reject_uppercase_digest_hex() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    assert!(valid_blake3_ref(VALID_REF));
    assert!(!valid_blake3_ref(&VALID_REF.to_ascii_uppercase().replacen("BLAKE3", "blake3", 1)));
    assert!(!valid_blake3_ref("blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaF"));
}

#[test]
fn envelope_issues_keep_role_then_member_check_order() {
    let mut members = complete_members();
    members[BASALT_MEMBER_INDEX].non_claims = &[OVERBROAD];
    members[UCAN_MEMBER_INDEX].verification_role = "";
    let shortened = &members[..LAST_REQUIRED_ROLE_INDEX];

    assert_eq!(
        validate_stack_evidence_envelope(&StackEvidenceEnvelope { members: shortened }),
        Err(vec![
            StackEvidenceIssue::MissingEvidenceOnlyNonClaim(StackEvidenceRole::Basalt),
            StackEvidenceIssue::OverbroadClaim(StackEvidenceRole::Basalt),
            StackEvidenceIssue::MissingVerificationRole(StackEvidenceRole::Ucan),
            StackEvidenceIssue::MissingRole(StackEvidenceRole::Mantle),
        ])
    );
}

#[test]
fn adapter_issues_keep_envelope_then_row_order() {
    // r[verify molten.evidence.valence_stack_adapter.fixtures.negative]
    let mut members = complete_adapter_members();
    members[BASALT_MEMBER_INDEX].artifact_ref = STALE_REF;
    let mut rows = default_valence_stack_adapter_rows().to_vec();
    rows[UCAN_MEMBER_INDEX].valence_schema = UNKNOWN_VALENCE_SCHEMA;

    assert_eq!(
        validate_valence_stack_adapter(&StackEvidenceEnvelope { members: &members }, &rows),
        Err(vec![
            ValenceStackAdapterIssue::StackEvidence(StackEvidenceIssue::MalformedArtifactRef(
                StackEvidenceRole::Basalt
            )),
            ValenceStackAdapterIssue::ValenceSchemaMismatch(StackEvidenceRole::Ucan),
        ])
    );
}
