//! Authority identity, context, revocation, receipt, admission, live-ref, and cleanup bytes.

#![cfg(test)]

use super::*;

fn context(subject: &str, not_before: Option<u64>) -> IoValue {
    crate::context_value(ContextValueInput {
        subject_ref: subject,
        capabilities: &[
            Capability {
                capability: "read".to_string(),
                scope: "catalog:public".to_string(),
                attenuation: "scoped".to_string(),
            },
            Capability {
                capability: "write:put".to_string(),
                scope: "*".to_string(),
                attenuation: "unattenuated".to_string(),
            },
        ],
        delegation_refs: &rs(&["delegation"]),
        not_before,
        expires_at: Some(20),
        revocation_refs: &rs(&["prior-revocation"]),
        key_refs: &rs(&["key-a", "key-b"]),
        policy_refs: &rs(&["policy"]),
        evidence_refs: &rs(&["evidence"]),
    })
    .expect("context value")
}

fn revocation(target_kind: &str, target_ref: &str, effective_at: u64) -> IoValue {
    crate::revocation_value(RevocationValueInput {
        target_kind,
        target_ref,
        reason: "operator revoke",
        effective_at,
        issuer_ref: &r("issuer"),
        evidence_refs: &rs(&["revocation-evidence"]),
    })
    .expect("revocation value")
}

fn admission(context: &IoValue, principal: &str, capability: &str, keys: &[String], time: u64) -> IoValue {
    let input = AuthorityAdmissionInput {
        context_value: context,
        expected_principal_ref: principal,
        requested_capability: capability,
        requested_scope: "catalog:public",
        logical_time: time,
        minimum_epoch: 1,
        current_key_refs: keys,
        revocation_values: &[],
    };
    crate::admit_authority(input).expect("admission").receipt.value
}

fn bound_assertion(authority_ref: &str) -> RuntimeAssertion {
    RuntimeAssertion {
        actor: "authority".to_string(),
        value: crate::runtime_value(&molten_preserves_shell::record("authority-bound-assertion", vec![
            molten_preserves_shell::record("authority", vec![molten_preserves_shell::string(authority_ref)]),
            molten_preserves_shell::record("value", vec![molten_preserves_shell::string("visible")]),
        ]))
        .expect("assertion value"),
        facet: None,
    }
}

fn cases() -> molten_node_host::error::Result<Vec<(&'static str, IoValue)>> {
    let subject = r("principal");
    let keys = rs(&["key-a", "key-b"]);
    let context = context(&subject, Some(2));
    let context_ref = crate::parse_context(&context).expect("parse context").context_ref;
    let identity = crate::identity_value(IdentityValueInput {
        identity_type: "principal",
        id: "alice",
        display_name: "Alice",
        key_refs: &keys,
        parent_refs: &rs(&["parent"]),
        metadata_refs: &[],
    })
    .expect("identity value");
    let receipt = crate::receipt_value(ReceiptValueInput {
        operation: "identity-check",
        decision: "fail",
        context_ref: None,
        capability: "read",
        scope: "store",
        logical_time: 7,
        diagnostics: &["identity-only", "no-context"],
    })?;
    let scope = crate::admit_capability_scope(&context, "read", "catalog:public", 5, &[revocation(
        "capability",
        &r("unrelated"),
        1,
    )])
    .expect("capability scope admission");
    let live_ref = crate::gatekeeper_resolve_live_ref(AuthorityAdmissionInput {
        context_value: &context,
        expected_principal_ref: &subject,
        requested_capability: "read",
        requested_scope: "catalog:public",
        logical_time: 5,
        minimum_epoch: 1,
        current_key_refs: &keys,
        revocation_values: &[],
    })
    .expect("live ref");
    let assertions = [bound_assertion(&context_ref), bound_assertion(&r("other"))];
    let revoke_context = revocation("authority-context", &context_ref, 6);
    let (_, cleanup) = crate::cleanup_for_revocation(&assertions, &revoke_context, 6).expect("cleanup");
    let (_, early) = crate::cleanup_for_revocation(&assertions, &revoke_context, 5).expect("early");
    let (_, other_kind) =
        crate::cleanup_for_revocation(&assertions, &revocation("key", &r("key-a"), 1), 6).expect("key");
    Ok(vec![
        ("identity", identity),
        ("context", context.clone()),
        ("revocation", revoke_context.clone()),
        ("receipt", receipt),
        ("admission-pass", admission(&context, &subject, "read", &keys, 5)),
        ("admission-fail", admission(&context, &r("mallory"), "write", &rs(&["key-a"]), 30)),
        ("capability-scope-admission", scope.receipt.value),
        ("live-ref", live_ref.value),
        ("cleanup-pass", cleanup.value),
        ("cleanup-not-effective", early.value),
        ("cleanup-other-kind", other_kind.value),
    ])
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn records_keep_pre_extraction_identities() -> molten_node_host::error::Result<()> {
    super::check(cases()?, goldens::EXPECTED);
    Ok(())
}

/// The pinned table lives with the kernel tests, which compare against the same rows.
#[path = "../../../molten-capability-authority-core/src/tests/authority/goldens.rs"]
mod goldens;
