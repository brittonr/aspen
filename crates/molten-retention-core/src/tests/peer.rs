// r[verify molten.resources.no_std_retention_and_resources_kernels]

mod binding;
mod flow;

use molten_preserves_core::model::*;

use super::*;
use crate::failure::*;
use crate::peer::answer::*;
use crate::peer::ask::*;
use crate::peer::intake::*;
use crate::vocab::*;

const RESPONSE_LABEL: &str = "retention-remote-gc-clearance-response-v1";
const WORKFLOW_LABEL: &str = "retention-remote-gc-clearance-live-workflow-v1";
const TAMPERED_PREFIX: &str = "remote-clearance-tampered-response:invalid harness artifact: ";

const CLEAN: ResponseTerms<'static> = ResponseTerms {
    evidence_refs: &[],
    retained_refs: &[],
    is_current: true,
    revoked_refs: &[],
    diagnostics: &[],
};

/// Who asks which holder about which object, under which remote, policy, and authority.
struct Scope {
    requester: String,
    holder: String,
    object: String,
    remote: String,
    policy: String,
    authority: String,
    evidence: Vec<String>,
}

fn scope(label: &str) -> Scope {
    Scope {
        requester: token(&format!("{label}-requester")),
        holder: token(&format!("{label}-holder")),
        object: token(&format!("{label}-object")),
        remote: token(&format!("{label}-remote")),
        policy: token(&format!("{label}-policy")),
        authority: token(&format!("{label}-authority")),
        evidence: vec![token(&format!("{label}-evidence"))],
    }
}

fn request_input<'a>(scope: &'a Scope, retention_class: &'a str) -> RemoteGcClearanceRequestInput<'a> {
    RemoteGcClearanceRequestInput {
        requester_ref: &scope.requester,
        peer_ref: &scope.holder,
        object_ref: &scope.object,
        object_kind: "blob",
        retention_class,
        action: ACTION_DELETE,
        remote_ref: &scope.remote,
        policy_ref: &scope.policy,
        authority_ref: &scope.authority,
        evidence_refs: &scope.evidence,
    }
}

fn request_value(scope: &Scope) -> PackedValue {
    remote_gc_clearance_request_value(&request_input(scope, CLASS_EPHEMERAL_CACHE)).expect("request value")
}

fn import_of(request: &PackedValue, response: &PackedValue) -> ClearanceImport {
    import_remote_gc_clearance_response(&ImportTerms {
        request_value: request,
        response_value: response,
        expected_peer_ref: None,
        expected_remote_ref: None,
    })
    .expect("import")
}

/// `value` with field `index` of its `<label ...>` record replaced.
fn with_field(value: &PackedValue, label: &str, arity: u64, index: usize, field: PackedValue) -> PackedValue {
    let mut fields = value.symbol_record_fields(label, arity).expect("record fields").to_vec();
    fields[index] = field;
    molten_preserves_core::build::record(label, fields)
}

/// `<label "reference" value>`.
fn tagged_ref(label: molten_preserves_core::view::FieldLabel<'_>, reference: &str, value: &PackedValue) -> PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![
        molten_preserves_core::build::string(reference),
        value.clone(),
    ])
}

fn denial(message: &str) -> KernelError {
    KernelError::invalid_harness(message)
}

fn notes(values: &[&str]) -> Vec<String> {
    values.iter().map(|note| note.to_string()).collect()
}

#[test]
fn request_round_trips_through_its_canonical_record() {
    let scope = scope("a");
    let value = request_value(&scope);
    let request = parse_remote_gc_clearance_request(&value).expect("parsed request");
    assert_eq!(request.request_ref, molten_preserves_core::build::canonical_hash(&value));
    assert_eq!(
        (request.requester_ref.as_str(), request.peer_ref.as_str(), request.object_ref.as_str()),
        (scope.requester.as_str(), scope.holder.as_str(), scope.object.as_str())
    );
    assert_eq!((request.retention_class.as_str(), request.action.as_str()), (CLASS_EPHEMERAL_CACHE, ACTION_DELETE));
    assert_eq!(request.evidence_refs, scope.evidence);
    assert!(value.symbol_record_fields("retention-remote-gc-clearance-request-v1", 11).is_some());
    assert_eq!(
        remote_gc_clearance_request_value(&request_input(&scope, "forever")),
        Err(denial("unsupported retention class forever"))
    );
    assert_eq!(
        parse_remote_gc_clearance_request(&tagged_ref(
            molten_preserves_core::view::FieldLabel("request"),
            &request.request_ref,
            &value,
        )),
        Err(denial("expected <retention-remote-gc-clearance-request-v1 ...>"))
    );
}

#[test]
fn clean_response_issues_a_passing_clearance_with_both_evidence_sets() {
    let scope = scope("a");
    let request = request_value(&scope);
    let observed = vec![token("observed")];
    let terms = ResponseTerms {
        evidence_refs: &observed,
        ..CLEAN
    };
    let response = respond_to_request(&request, &terms).expect("response");
    assert_eq!(response.decision, "pass");
    assert_eq!(response.request_ref, molten_preserves_core::build::canonical_hash(&request));
    assert_eq!(response.response_ref, molten_preserves_core::build::canonical_hash(&response.value));
    assert_eq!(response.clearance.decision, "pass");
    assert_eq!(response.clearance.evidence_refs, vec![scope.evidence[0].clone(), observed[0].clone()]);
    assert_eq!(response.clearance.peer_ref, scope.holder);
    assert!(response.clearance.is_current);
    assert!(response.diagnostics.is_empty());
    assert_eq!(parse_remote_gc_clearance_response(&response.value), Ok(response.clone()));
}

#[test]
fn clean_import_passes_and_returns_the_clearance_to_store_first() {
    let scope = scope("a");
    let request = request_value(&scope);
    let response = respond_to_request(&request, &CLEAN).expect("response");
    let outcome = import_of(&request, &response.value);
    assert_eq!(outcome.clearance, Some(response.clearance.clone()));
    let import = outcome.import;
    assert_eq!(import.decision, "pass");
    assert_eq!(import.clearance_ref, Some(response.clearance_ref.clone()));
    assert_eq!(import.response_ref, response.response_ref);
    assert_eq!(import.request_ref, molten_preserves_core::build::canonical_hash(&request));
    assert_eq!(
        (import.peer_ref.as_str(), import.remote_ref.as_str()),
        (scope.holder.as_str(), scope.remote.as_str())
    );
    assert!(import.diagnostics.is_empty());
    assert_eq!(parse_remote_gc_clearance_import(&import.value), Ok(import.clone()));
}

#[test]
fn stale_revoked_and_retained_copies_deny_the_response_and_the_import() {
    let request = request_value(&scope("a"));
    let marked = vec![token("marked")];
    let cases = [
        (
            ResponseTerms {
                is_current: false,
                ..CLEAN
            },
            "remote-clearance-stale",
        ),
        (
            ResponseTerms {
                revoked_refs: &marked,
                ..CLEAN
            },
            "remote-clearance-revoked",
        ),
        (
            ResponseTerms {
                retained_refs: &marked,
                ..CLEAN
            },
            "remote-clearance-retained",
        ),
    ];
    for (terms, note) in cases {
        let response = respond_to_request(&request, &terms).expect("response");
        assert_eq!((response.decision.as_str(), response.clearance.decision.as_str()), ("deny", "deny"));
        assert_eq!(response.diagnostics, notes(&[note]));
        let outcome = import_of(&request, &response.value);
        assert_eq!(outcome.clearance, None);
        assert_eq!(outcome.import.clearance_ref, None);
        assert_eq!(
            outcome.import.diagnostics,
            notes(&[
                "remote-clearance-response-not-pass",
                "remote-clearance-not-pass",
                note,
                note
            ])
        );
    }
    let caller = notes(&["holder-audit-pending"]);
    let terms = ResponseTerms {
        is_current: false,
        revoked_refs: &marked,
        retained_refs: &marked,
        diagnostics: &caller,
        ..CLEAN
    };
    let response = respond_to_request(&request, &terms).expect("response");
    assert_eq!(
        response.diagnostics,
        notes(&[
            "holder-audit-pending",
            "remote-clearance-stale",
            "remote-clearance-revoked",
            "remote-clearance-retained",
        ])
    );
}

#[hegel::test(test_cases = 32)]
fn hegel_response_passes_only_for_a_current_unrevoked_unretained_copy(tc: hegel::TestCase) {
    let is_current = tc.draw(hegel::generators::booleans());
    let has_revoked = tc.draw(hegel::generators::booleans());
    let has_retained = tc.draw(hegel::generators::booleans());
    let marked = vec![token("marked")];
    let terms = ResponseTerms {
        is_current,
        revoked_refs: if has_revoked { marked.as_slice() } else { &[] },
        retained_refs: if has_retained { marked.as_slice() } else { &[] },
        ..CLEAN
    };
    let request = request_value(&scope("a"));
    let response = respond_to_request(&request, &terms).expect("response");
    let is_clean = is_current && !has_revoked && !has_retained;
    assert_eq!(response.decision == "pass", is_clean);
    let outcome = import_of(&request, &response.value);
    assert_eq!(outcome.clearance.is_some(), is_clean);
    assert_eq!(outcome.import.diagnostics.is_empty(), is_clean);
}
