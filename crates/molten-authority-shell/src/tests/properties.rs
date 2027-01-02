use super::*;

/// Builds a receipt for an identity check with no authority context and reports whether it records
/// a failure.
fn identity_only_receipt_fails(salt: u64) -> Result<bool> {
    let receipt = receipt_value(ReceiptValueInput {
        operation: "identity-only",
        decision: "fail",
        context_ref: None,
        capability: "read",
        scope: "scope",
        logical_time: salt,
        diagnostics: &[],
    })?;
    Ok(molten_preserves_shell::to_text(&receipt)?.contains("fail"))
}

#[hegel::test(test_cases = 16)]
fn hegel_attenuation_monotonicity_identity_no_authority_and_cleanup(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let subject = ref_for(&format!("principal-{salt}"));
    let identity_id = format!("p-{salt}");
    let identity_value = identity_value(IdentityValueInput {
        identity_type: "principal",
        id: &identity_id,
        display_name: "principal",
        key_refs: &[],
        parent_refs: &[],
        metadata_refs: &[],
    })
    .expect("identity");
    parse_identity(&identity_value).expect("identity parses");
    assert!(matches!(identity_only_receipt_fails(salt), Ok(true)));

    let scope = format!("scope:{salt}");
    let context_value = context_value(ContextValueInput {
        subject_ref: &subject,
        capabilities: &[Grant {
            capability: "read".to_string(),
            scope: scope.clone(),
            attenuation: "scoped".to_string(),
        }],
        delegation_refs: &[],
        not_before: None,
        expires_at: None,
        revocation_refs: &[],
        key_refs: &[ref_for("key")],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("context");
    assert_eq!(
        admit_with_key(TestAdmit {
            context_value: &context_value,
            expected_principal_ref: &subject,
            requested_capability: "read",
            requested_scope: &scope,
            logical_time: salt,
            revocation_values: &[],
        })
        .expect("same scope")
        .decision,
        "pass"
    );
    assert_eq!(
        admit_with_key(TestAdmit {
            context_value: &context_value,
            expected_principal_ref: &subject,
            requested_capability: "read",
            requested_scope: "other-scope",
            logical_time: salt,
            revocation_values: &[],
        })
        .expect("other scope")
        .decision,
        "fail"
    );
    let context = parse_context(&context_value).expect("context");
    let revocation = revocation_value(RevocationValueInput {
        target_kind: "authority-context",
        target_ref: &context.context_ref,
        reason: "cleanup",
        effective_at: salt,
        issuer_ref: &subject,
        evidence_refs: &[],
    })
    .expect("revocation");
    let assertion = RuntimeAssertion {
        actor: "authority".to_string(),
        value: crate::runtime_value(&molten_preserves_shell::record("authority-bound-assertion", vec![
            molten_preserves_shell::record("authority", vec![molten_preserves_shell::string(&context.context_ref)]),
            molten_preserves_shell::record("value", vec![molten_preserves_shell::string("x")]),
        ]))
        .expect("assertion value"),
        facet: None,
    };
    let (remaining, _) = cleanup_for_revocation(&[assertion], &revocation, salt).expect("cleanup");
    assert!(remaining.is_empty());
}
