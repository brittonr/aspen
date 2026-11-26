//! Authority vocabularies, field validation, capability matching, and nominal context admission.

use super::support::test_ref;
use crate::authority::Capability;
use crate::authority::Context;
use crate::authority::attenuation_allows;
use crate::authority::capability_allows_current_action;
use crate::authority::capability_name_matches;
use crate::authority::nominal::admit_context_refs;
use crate::authority::nominal::admit_currentness_request;
use crate::authority::require_ref;
use crate::authority::validate_capability;
use crate::authority::validate_identity_type;
use crate::authority::validate_revocation_target;
use crate::error::AuthorityError;

fn capability(name: &str, scope: &str, attenuation: &str) -> Capability {
    Capability {
        capability: name.to_string(),
        scope: scope.to_string(),
        attenuation: attenuation.to_string(),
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
fn capability_matching_admits_exact_wildcard_and_operation_pairs_only() {
    assert!(capability_name_matches("read", "read", "read"));
    assert!(capability_name_matches("*", "read", "list"));
    assert!(capability_name_matches("list", "read", "list"));
    assert!(capability_name_matches("read:list", "read", "list"));
    assert!(!capability_name_matches("read:lis", "read", "list"));
    assert!(!capability_name_matches("read:list:extra", "read", "list"));
    assert!(!capability_name_matches("readlist", "read", "list"));
    assert!(!capability_name_matches("write", "read", "list"));
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[hegel::test(test_cases = 128)]
fn capability_name_matching_equals_the_formatted_operation_pair(tc: hegel::TestCase) {
    let alphabet = || hegel::generators::sampled_from(vec!["", "*", "a", "b", ":", "a:b", "b:a", "a:", ":b"]);
    let capability = tc.draw(alphabet());
    let requested_capability = tc.draw(alphabet());
    let requested_operation = tc.draw(alphabet());
    let pair = format!("{requested_capability}:{requested_operation}");
    let expected = capability == "*"
        || capability == requested_capability
        || capability == requested_operation
        || capability == pair;
    assert_eq!(capability_name_matches(capability, requested_capability, requested_operation), expected);
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn current_action_needs_name_scope_and_admitted_attenuation() {
    let scoped = capability("read", "catalog:public", "scoped");
    assert!(capability_allows_current_action(&scoped, "read", "read", "catalog:public"));
    assert!(!capability_allows_current_action(&scoped, "read", "read", "catalog:private"));
    let wildcard_scope = capability("read", "*", "unattenuated");
    assert!(capability_allows_current_action(&wildcard_scope, "read", "read", "catalog:private"));
    let unknown_attenuation = capability("read", "catalog:public", "broad");
    assert!(!capability_allows_current_action(&unknown_attenuation, "read", "read", "catalog:public"));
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
    let blank = validate_capability(&capability("read", "  ", "scoped")).expect_err("blank scope");
    assert_eq!(blank, AuthorityError::Empty {
        field: "authority capability scope"
    });
    let reference = require_ref("sha256:00", "authority context subject ref").expect_err("bad ref");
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
    let request = admit_currentness_request(&subject, "read", &[test_ref("key")]).expect("request refs");
    assert_eq!(request.principal, admitted.subject);
    let denied = admit_context_refs(&context(String::new(), Vec::new())).expect_err("empty subject");
    assert!(matches!(denied, AuthorityError::NominalReference(_)));
    assert!(denied.to_string().starts_with("nominal reference admission failed: "));
}
