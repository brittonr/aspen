use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_stack_evidence_envelope(
    envelope: &StackEvidenceEnvelope<'_>,
) -> Result<StackEvidenceSummary, Vec<StackEvidenceIssue>> {
    let mut issues = Vec::with_capacity(REQUIRED_ROLE_COUNT);
    for role in REQUIRED_ROLES {
        let matching_members = matching_role_members(envelope.members, role);
        if matching_members.is_empty() {
            issues.push(StackEvidenceIssue::MissingRole(role));
            continue;
        }
        if matching_members.len() > 1 {
            issues.push(StackEvidenceIssue::DuplicateRole(role));
        }
        for member in matching_members {
            validate_member(member, &mut issues);
        }
    }
    if issues.is_empty() {
        debug_assert!(envelope.members.len() >= REQUIRED_ROLE_COUNT);
        debug_assert!(REQUIRED_ROLES.iter().all(|role| !matching_role_members(envelope.members, *role).is_empty()));
        Ok(StackEvidenceSummary {
            member_count: envelope.members.len(),
            required_roles_present: true,
        })
    } else {
        Err(issues)
    }
}

pub fn default_valence_stack_adapter_rows() -> &'static [ValenceStackAdapterRow<'static>] {
    &DEFAULT_VALENCE_STACK_ADAPTER_ROWS
}

// r[impl molten.evidence.valence_stack_adapter.validation]
pub fn validate_valence_stack_adapter(
    envelope: &StackEvidenceEnvelope<'_>,
    rows: &[ValenceStackAdapterRow<'_>],
) -> Result<ValenceStackAdapterReport, Vec<ValenceStackAdapterIssue>> {
    let mut issues = Vec::with_capacity(REQUIRED_ROLE_COUNT);
    if let Err(stack_issues) = validate_stack_evidence_envelope(envelope) {
        issues.extend(stack_issues.into_iter().map(ValenceStackAdapterIssue::StackEvidence));
    }

    for role in REQUIRED_ROLES {
        let matching_rows = matching_valence_rows(rows, role);
        if matching_rows.is_empty() {
            issues.push(ValenceStackAdapterIssue::MissingValenceRow(role));
            continue;
        }
        if matching_rows.len() > 1 {
            issues.push(ValenceStackAdapterIssue::DuplicateValenceRow(role));
        }
        for row in matching_rows {
            validate_valence_row(row, &mut issues);
            if let Some(member) = matching_role_members(envelope.members, role).first() {
                validate_member_against_valence_row(member, row, &mut issues);
            }
        }
    }

    if !issues.is_empty() {
        return Err(issues);
    }

    let mapped_rows = mapped_valence_rows(envelope, rows);
    debug_assert_eq!(mapped_rows.len(), REQUIRED_ROLE_COUNT);
    debug_assert!(envelope.members.len() >= REQUIRED_ROLE_COUNT);
    Ok(ValenceStackAdapterReport {
        member_count: envelope.members.len(),
        mapped_rows,
        supported_claim: VALENCE_ADAPTER_SUPPORTED_CLAIM,
    })
}

fn matching_role_members<'a>(
    members: &'a [StackEvidenceMember<'a>],
    role: StackEvidenceRole,
) -> Vec<&'a StackEvidenceMember<'a>> {
    members.iter().filter(|member| member.role == role).collect()
}

fn matching_valence_rows<'a>(
    rows: &'a [ValenceStackAdapterRow<'a>],
    role: StackEvidenceRole,
) -> Vec<&'a ValenceStackAdapterRow<'a>> {
    rows.iter().filter(|row| row.molten_role == role).collect()
}

fn validate_member(member: &StackEvidenceMember<'_>, issues: &mut impl VecSink<StackEvidenceIssue>) {
    if !valid_blake3_ref(member.artifact_ref) {
        issues.push_item(StackEvidenceIssue::MalformedArtifactRef(member.role));
    }
    if !supported_stack_schema(member.schema) {
        issues.push_item(StackEvidenceIssue::UnsupportedSchema(member.role));
    }
    if member.verification_role.is_empty() {
        issues.push_item(StackEvidenceIssue::MissingVerificationRole(member.role));
    }
    if !member.non_claims.iter().any(|claim| claim.contains(EVIDENCE_ONLY_NON_CLAIM)) {
        issues.push_item(StackEvidenceIssue::MissingEvidenceOnlyNonClaim(member.role));
    }
    if member.non_claims.iter().any(|claim| claim.contains(OVERBROAD_AUTHORITY_CLAIM)) {
        issues.push_item(StackEvidenceIssue::OverbroadClaim(member.role));
    }
}

fn validate_valence_row(row: &ValenceStackAdapterRow<'_>, issues: &mut Vec<ValenceStackAdapterIssue>) {
    let before = issues.len();
    if row.molten_schema != STACK_MEMBER_SCHEMA {
        issues.push_item(ValenceStackAdapterIssue::MoltenSchemaMismatch(row.molten_role));
    }
    if row.valence_role != expected_valence_role(row.molten_role) {
        issues.push_item(ValenceStackAdapterIssue::ValenceRoleMismatch(row.molten_role));
    }
    if row.valence_schema != expected_valence_schema(row.molten_role) {
        issues.push_item(ValenceStackAdapterIssue::ValenceSchemaMismatch(row.molten_role));
    }
    if row.verification_role != expected_verification_role(row.molten_role) {
        issues.push_item(ValenceStackAdapterIssue::VerificationRoleMismatch(row.molten_role));
    }
    if !row.required_non_claim.contains(EVIDENCE_ONLY_NON_CLAIM) {
        issues.push_item(ValenceStackAdapterIssue::MissingValenceNonClaim(row.molten_role));
    }
    if row.required_non_claim.contains(OVERBROAD_AUTHORITY_CLAIM) {
        issues.push_item(ValenceStackAdapterIssue::ValenceAuthorityOverclaim(row.molten_role));
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || row.molten_schema == STACK_MEMBER_SCHEMA);
}

fn validate_member_against_valence_row(
    member: &StackEvidenceMember<'_>,
    row: &ValenceStackAdapterRow<'_>,
    issues: &mut impl VecSink<ValenceStackAdapterIssue>,
) {
    if member.schema != row.molten_schema {
        issues.push_item(ValenceStackAdapterIssue::MoltenSchemaMismatch(member.role));
    }
    if member.verification_role != row.verification_role {
        issues.push_item(ValenceStackAdapterIssue::VerificationRoleMismatch(member.role));
    }
    if !member.non_claims.contains(&row.required_non_claim) {
        issues.push_item(ValenceStackAdapterIssue::MissingValenceNonClaim(member.role));
    }
}

fn mapped_valence_rows(
    envelope: &StackEvidenceEnvelope<'_>,
    rows: &[ValenceStackAdapterRow<'_>],
) -> Vec<ValenceStackAdapterReportRow> {
    REQUIRED_ROLES.into_iter().filter_map(|role| mapped_valence_row(envelope, rows, role)).collect()
}

fn mapped_valence_row(
    envelope: &StackEvidenceEnvelope<'_>,
    rows: &[ValenceStackAdapterRow<'_>],
    role: StackEvidenceRole,
) -> Option<ValenceStackAdapterReportRow> {
    // Validation admits only an envelope with one member and one row for every required role,
    // so both lookups find a value on this path.
    let member = matching_role_members(envelope.members, role).into_iter().next()?;
    let row = matching_valence_rows(rows, role).into_iter().next()?;
    Some(ValenceStackAdapterReportRow {
        molten_role: role,
        molten_schema: row.molten_schema.to_string(),
        valence_role: row.valence_role.to_string(),
        valence_schema: row.valence_schema.to_string(),
        artifact_ref: member.artifact_ref.to_string(),
        verification_role: member.verification_role.to_string(),
    })
}
