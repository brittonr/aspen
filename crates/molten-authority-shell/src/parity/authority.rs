//! Authority identity, context, revocation, receipt, admission, live-ref, and cleanup bytes.

#![cfg(test)]

use super::*;

fn context(subject: &str, not_before: Option<u64>) -> IoValue {
    crate::context_value(ContextValueInput {
        subject_ref: subject,
        capabilities: &[
            Grant {
                capability: "read".to_string(),
                scope: "catalog:public".to_string(),
                attenuation: "scoped".to_string(),
            },
            Grant {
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

struct RevocationSpec<'a> {
    target_kind: &'a str,
    target_ref: &'a str,
    effective_at: u64,
}

struct AdmissionSpec<'a> {
    context: &'a IoValue,
    principal: &'a str,
    capability: &'a str,
    keys: &'a [String],
    time: u64,
}

fn revocation(spec: RevocationSpec<'_>) -> IoValue {
    crate::revocation_value(RevocationValueInput {
        target_kind: spec.target_kind,
        target_ref: spec.target_ref,
        reason: "operator revoke",
        effective_at: spec.effective_at,
        issuer_ref: &r("issuer"),
        evidence_refs: &rs(&["revocation-evidence"]),
    })
    .expect("revocation value")
}

fn admission(spec: AdmissionSpec<'_>) -> IoValue {
    let input = ContextAdmissionInput {
        context_value: spec.context,
        expected_principal_ref: spec.principal,
        requested_capability: spec.capability,
        requested_scope: "catalog:public",
        logical_time: spec.time,
        minimum_epoch: 1,
        current_key_refs: spec.keys,
        revocation_values: &[],
    };
    crate::admit_context(input).expect("admission").receipt.value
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

fn cleanup_cases(context_ref: &str) -> (IoValue, Vec<(&'static str, IoValue)>) {
    let assertions = [bound_assertion(context_ref), bound_assertion(&r("other"))];
    let revoke_context = revocation(RevocationSpec {
        target_kind: "authority-context",
        target_ref: context_ref,
        effective_at: 6,
    });
    let (_, cleanup) = crate::cleanup_for_revocation(&assertions, &revoke_context, 6).expect("cleanup");
    let (_, early) = crate::cleanup_for_revocation(&assertions, &revoke_context, 5).expect("early");
    let revoke_key = revocation(RevocationSpec {
        target_kind: "key",
        target_ref: &r("key-a"),
        effective_at: 1,
    });
    let (_, other_kind) = crate::cleanup_for_revocation(&assertions, &revoke_key, 6).expect("key");
    let rows = vec![
        ("cleanup-pass", cleanup.value),
        ("cleanup-not-effective", early.value),
        ("cleanup-other-kind", other_kind.value),
    ];
    assert!(!context_ref.is_empty());
    assert_eq!(rows.len(), 3);
    (revoke_context, rows)
}

fn scope_and_live_cases(context: &IoValue, subject: &str, keys: &[String]) -> Vec<(&'static str, IoValue)> {
    let unrelated = revocation(RevocationSpec {
        target_kind: "capability",
        target_ref: &r("unrelated"),
        effective_at: 1,
    });
    let scope = crate::admit_capability_scope(crate::GrantScopeAdmissionInput {
        context_value: context,
        requested_capability: "read",
        requested_scope: "catalog:public",
        logical_time: 5,
        revocation_values: &[unrelated],
    })
    .expect("capability scope admission");
    let live_ref = crate::gatekeeper_resolve_live_ref(ContextAdmissionInput {
        context_value: context,
        expected_principal_ref: subject,
        requested_capability: "read",
        requested_scope: "catalog:public",
        logical_time: 5,
        minimum_epoch: 1,
        current_key_refs: keys,
        revocation_values: &[],
    })
    .expect("live ref");
    let (mallory, mallory_keys) = (r("mallory"), rs(&["key-a"]));
    let rows = vec![
        (
            "admission-pass",
            admission(AdmissionSpec {
                context,
                principal: subject,
                capability: "read",
                keys,
                time: 5,
            }),
        ),
        (
            "admission-fail",
            admission(AdmissionSpec {
                context,
                principal: &mallory,
                capability: "write",
                keys: &mallory_keys,
                time: 30,
            }),
        ),
        ("capability-scope-admission", scope.receipt.value),
        ("live-ref", live_ref.value),
    ];
    assert!(!subject.is_empty());
    assert_eq!(rows.len(), 4);
    rows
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
    let (revoke_context, cleanups) = cleanup_cases(&context_ref);
    let mut rows = vec![
        ("identity", identity),
        ("context", context.clone()),
        ("revocation", revoke_context),
        ("receipt", receipt),
    ];
    rows.extend(scope_and_live_cases(&context, &subject, &keys));
    rows.extend(cleanups);
    assert!(!context_ref.is_empty());
    assert_eq!(rows.len(), goldens::EXPECTED.len());
    Ok(rows)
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
