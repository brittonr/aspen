use super::*;

pub fn profile() -> AuditProfile {
    // r[impl aspen.ast_grep_runtime_authority_audits.profile]
    // r[impl aspen.ast_grep_runtime_authority_audits.inventory]
    AuditProfile {
        id: AST_GREP_PROFILE_ID.to_string(),
        surfaces: required_surfaces(),
        rules: inventory_rules(),
        non_claims: required_non_claims(),
    }
}

pub fn validate_profile(profile: &AuditProfile) -> AuditProfileValidation {
    // r[impl aspen.ast_grep_runtime_authority_audits.profile]
    // r[impl aspen.ast_grep_runtime_authority_audits.fixtures]
    let mut diagnostics = Vec::new();
    if profile.id != AST_GREP_PROFILE_ID {
        diagnostics.push(format!("ast-grep audit profile id must be {AST_GREP_PROFILE_ID}, got {}", profile.id));
    }

    require_items(
        "surface",
        REQUIRED_SURFACES,
        profile.surfaces.iter().map(|surface| surface.id.as_str()),
        &mut diagnostics,
    );
    require_items(
        "inventory category",
        REQUIRED_INVENTORY_CATEGORIES,
        profile.rules.iter().map(|rule| rule.category.as_str()),
        &mut diagnostics,
    );
    require_items("non-claim", REQUIRED_NON_CLAIMS, profile.non_claims.iter().map(String::as_str), &mut diagnostics);

    diagnostics.extend(
        profile
            .rules
            .iter()
            .filter(|rule| {
                rule.posture.requires_fixtures() && (rule.positive_fixture.is_none() || rule.negative_fixture.is_none())
            })
            .map(|rule| {
                format!(
                    "rule {} cannot become {} without positive and negative fixtures",
                    rule.id,
                    rule.posture.as_str()
                )
            }),
    );

    let validation = AuditProfileValidation {
        valid: diagnostics.is_empty(),
        diagnostics,
    };
    debug_assert!(validation.valid || !validation.diagnostics.is_empty());
    debug_assert!(!validation.valid || profile.id == AST_GREP_PROFILE_ID);
    validation
}

/// Builds a receipt whose supplied rule-bundle and scan-scope identities are recomputed from
/// `measurement`; a supplied identity that differs from the measured bytes, or a finding outside
/// the scanned inventory, invalidates the receipt.
pub fn build_audit_receipt(input: ScanInput, measurement: &ScanMeasurement<'_>) -> AuditReceipt {
    // r[impl aspen.ast_grep_runtime_authority_audits.identity]
    // r[impl aspen.ast_grep_runtime_authority_audits.evidence_gates]
    let finding_rule_ids = finding_rule_ids(&input.findings);
    let checks = audit_checks(&input, measurement);
    let is_valid = checks.iter().all(|candidate| candidate.passed);
    let receipt = AuditReceipt {
        profile_id: input.profile.id,
        ast_grep_version: input.ast_grep_version,
        rule_bundle_hash: input.rule_bundle_hash,
        scan_scope_hash: input.scan_scope_hash,
        evidence_gate_run_ref: input.evidence_gate_run_ref,
        decision: if is_valid {
            RECEIPT_DECISION_EVIDENCE_ONLY.to_string()
        } else {
            RECEIPT_DECISION_INVALID.to_string()
        },
        claim_scope: CLAIM_SCOPE_STRUCTURAL_HYGIENE.to_string(),
        finding_count: input.findings.len(),
        finding_rule_ids,
        non_claims: input.profile.non_claims,
        checks,
    };
    debug_assert_eq!(receipt.finding_count, input.findings.len());
    debug_assert_eq!(receipt.decision == RECEIPT_DECISION_EVIDENCE_ONLY, is_valid);
    receipt
}
