//! Authority vocabularies, field validation, capability matching, and nominal context admission.

use crate::delegation::*;
use crate::denial::*;
use crate::tests::support::*;

struct GrantSpec<'a> {
    name: &'a str,
    scope: &'a str,
    attenuation: &'a str,
}

fn sample_grant(spec: GrantSpec<'_>) -> Grant {
    Grant {
        capability: spec.name.to_string(),
        scope: spec.scope.to_string(),
        attenuation: spec.attenuation.to_string(),
    }
}

fn context(subject_ref: String, key_refs: Vec<String>) -> Context<()> {
    Context {
        context_ref: test_ref("context"),
        subject_ref,
        capabilities: Vec::new(),
        delegation_refs: Vec::new(),
        not_before: None,
        expires_at: None,
        revocation_refs: Vec::new(),
        key_refs,
        policy_refs: Vec::new(),
        evidence_refs: Vec::new(),
        value: (),
    }
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn grant_matching_admits_exact_wildcard_and_operation_pairs_only() {
    let read_read = RequestedGrantOp {
        capability: "read",
        operation: "read",
    };
    let read_list = RequestedGrantOp {
        capability: "read",
        operation: "list",
    };
    assert!(grant_name_matches("read", read_read));
    assert!(grant_name_matches("*", read_list));
    assert!(grant_name_matches("list", read_list));
    assert!(grant_name_matches("read:list", read_list));
    assert!(!grant_name_matches("read:lis", read_list));
    assert!(!grant_name_matches("read:list:extra", read_list));
    assert!(!grant_name_matches("readlist", read_list));
    assert!(!grant_name_matches("write", read_list));
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[hegel::test(test_cases = 128)]
fn capability_name_matching_equals_the_formatted_operation_pair(tc: hegel::TestCase) {
    let alphabet = || hegel::generators::sampled_from(vec!["", "*", "a", "b", ":", "a:b", "b:a", "a:", ":b"]);
    let capability = tc.draw(alphabet());
    let requested_capability = tc.draw(alphabet());
    let requested_operation = tc.draw(alphabet());
    let pair = format!("{requested_capability}:{requested_operation}");
    let is_expected = capability == "*"
        || capability == requested_capability
        || capability == requested_operation
        || capability == pair;
    assert_eq!(
        grant_name_matches(capability, RequestedGrantOp {
            capability: requested_capability,
            operation: requested_operation,
        }),
        is_expected
    );
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn current_action_needs_name_scope_and_admitted_attenuation() {
    let public_read = RequestedGrantAction {
        capability: "read",
        operation: "read",
        scope: "catalog:public",
    };
    let private_read = RequestedGrantAction {
        capability: "read",
        operation: "read",
        scope: "catalog:private",
    };
    let scoped = sample_grant(GrantSpec {
        name: "read",
        scope: "catalog:public",
        attenuation: "scoped",
    });
    assert!(grant_allows_current_action(&scoped, public_read));
    assert!(!grant_allows_current_action(&scoped, private_read));
    let wildcard_scope = sample_grant(GrantSpec {
        name: "read",
        scope: "*",
        attenuation: "unattenuated",
    });
    assert!(grant_allows_current_action(&wildcard_scope, private_read));
    let unknown_attenuation = sample_grant(GrantSpec {
        name: "read",
        scope: "catalog:public",
        attenuation: "broad",
    });
    assert!(!grant_allows_current_action(&unknown_attenuation, public_read));
    assert!(attenuation_allows("*"));
    assert!(!attenuation_allows("attenuated"));
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn vocabulary_and_field_denials_keep_shell_messages() {
    assert!(validate_identity_type("service").is_ok());
    let identity = validate_identity_type("robot").expect_err("unknown identity type");
    assert_eq!(identity.to_string(), "unsupported authority identity type robot");
    assert!(validate_revocation_target("authority-context").is_ok());
    let target = validate_revocation_target("planet").expect_err("unknown target");
    assert_eq!(target.to_string(), "unsupported authority revocation target planet");
    let blank = validate_grant(&sample_grant(GrantSpec {
        name: "read",
        scope: "  ",
        attenuation: "scoped",
    }))
    .expect_err("blank scope");
    assert_eq!(blank, KernelError::Empty {
        field: "authority capability scope"
    });
    let reference =
        require_ref("sha256:00", crate::wire::FieldLabel("authority context subject ref")).expect_err("bad ref");
    assert_eq!(
        reference.to_string(),
        "expected canonical content ref for authority context subject ref, got sha256:00: invalid harness artifact: \
         content ref must start with blake3:, got sha256:00"
    );
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn nominal_context_admission_types_every_reference_or_denies() {
    let subject = test_ref("principal");
    let admitted = admit_context_refs(&context(subject.clone(), vec![test_ref("key")])).expect("admitted refs");
    assert_eq!(admitted.subject.as_str(), subject);
    assert_eq!(admitted.keys.len(), 1);
    let key_refs = [test_ref("key")];
    let request = admit_currentness_request(CurrentnessRequestRefs {
        requested_principal_ref: &subject,
        requested_operation: "read",
        current_key_refs: &key_refs,
    })
    .expect("request refs");
    assert_eq!(request.principal, admitted.subject);
    let denied = admit_context_refs(&context(String::new(), Vec::new())).expect_err("empty subject");
    assert!(matches!(denied, KernelError::NominalReference(_)));
    assert!(denied.to_string().starts_with("nominal reference admission failed: "));
}
