//! Authority identity, context, revocation, receipt, admission, live-ref, and cleanup bytes.

use super::IoValue;
use super::r;
use super::rs;
use crate::delegation::AuthorityAdmissionInput;
use crate::delegation::Capability;
use crate::delegation::ContextValueInput;
use crate::delegation::IdentityValueInput;
use crate::delegation::ReceiptValueInput;
use crate::delegation::RevocationValueInput;

fn context(subject: &str, not_before: Option<u64>) -> IoValue {
    crate::delegation::context_value(ContextValueInput {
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
    crate::delegation::revocation_value(RevocationValueInput {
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
    crate::delegation::admit_authority(input).expect("admission").receipt.value
}

fn bound_assertion(authority_ref: &str) -> crate::runtime::RuntimeAssertion {
    crate::runtime::RuntimeAssertion {
        actor: "authority".to_string(),
        value: crate::runtime::RuntimeValue::new(crate::preserves_rail::record("authority-bound-assertion", vec![
            crate::preserves_rail::record("authority", vec![crate::preserves_rail::string(authority_ref)]),
            crate::preserves_rail::record("value", vec![crate::preserves_rail::string("visible")]),
        ]))
        .expect("assertion value"),
        facet: None,
    }
}

fn cases() -> Vec<(&'static str, IoValue)> {
    let subject = r("principal");
    let keys = rs(&["key-a", "key-b"]);
    let context = context(&subject, Some(2));
    let context_ref = crate::delegation::parse_context(&context).expect("parse context").context_ref;
    let identity = crate::delegation::identity_value(IdentityValueInput {
        identity_type: "principal",
        id: "alice",
        display_name: "Alice",
        key_refs: &keys,
        parent_refs: &rs(&["parent"]),
        metadata_refs: &[],
    })
    .expect("identity value");
    let receipt = crate::delegation::receipt_value(ReceiptValueInput {
        operation: "identity-check",
        decision: "fail",
        context_ref: None,
        capability: "read",
        scope: "store",
        logical_time: 7,
        diagnostics: &["identity-only", "no-context"],
    });
    let scope = crate::delegation::admit_capability_scope(&context, "read", "catalog:public", 5, &[revocation(
        "capability",
        &r("unrelated"),
        1,
    )])
    .expect("capability scope admission");
    let live_ref = crate::delegation::gatekeeper_resolve_live_ref(AuthorityAdmissionInput {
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
    let (_, cleanup) = crate::delegation::cleanup_for_revocation(&assertions, &revoke_context, 6).expect("cleanup");
    let (_, early) = crate::delegation::cleanup_for_revocation(&assertions, &revoke_context, 5).expect("early");
    let (_, other_kind) =
        crate::delegation::cleanup_for_revocation(&assertions, &revocation("key", &r("key-a"), 1), 6).expect("key");
    vec![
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
    ]
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn authority_records_keep_pre_extraction_identities() {
    super::check(cases(), EXPECTED);
}

const EXPECTED: &[(&str, &str)] = &[
    ("identity", "blake3:29e0191d3ea4f058892e9ae4cd078d99f77858f35720d5bd577ddaced3bb5631"),
    ("context", "blake3:84c50feff1cba03b1dfb01e1f7233ee7e563a021ebae7a14ec818013d9397daa"),
    ("revocation", "blake3:1fc35d40919e930d4531b579053a2ab8e9c33401ab1831542d9dcc4495f74c46"),
    ("receipt", "blake3:8d4302fdde7d0978b9c558b8e2be3688fa40c0f5f7bc096db4a2989ed0891ca5"),
    ("admission-pass", "blake3:2f37cb55f811182a9dd4c2672ac86c5334d5836e4f133cdea56855798910a22e"),
    ("admission-fail", "blake3:2c0465b0e39fa077b5bc53122a678ca02309b5f03132bba0efaf0d48e0ba0619"),
    (
        "capability-scope-admission",
        "blake3:7246f06906f7de26153a95e36f69552c9cc7d10fa5ecc431bd1e2214e567a7a8",
    ),
    ("live-ref", "blake3:2b5938fc681bfcdf1417856b8ed20d006099c3dde72751d27dd533f05415cf44"),
    ("cleanup-pass", "blake3:76ab758d5b7924f2dcb690349be39a70e3950c07de01b1dba4c1af281952a1c5"),
    ("cleanup-not-effective", "blake3:5dab5843f01ef9c332a1dc84b771963358075df1918a8d180c412c3868b6b18d"),
    ("cleanup-other-kind", "blake3:ce5135cb461f463ff50576fc880b722a1ce07ddba0ee4991a4ddaf84f325c536"),
];
