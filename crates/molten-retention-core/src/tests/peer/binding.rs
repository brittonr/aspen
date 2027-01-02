// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! Imports of mismatched or tampered responses, parser denials, and stored clearance reads.

use super::*;
use crate::peer::embed::*;
use crate::peer::slip::*;
use crate::port::*;

#[test]
fn response_to_another_request_is_denied_with_each_mismatched_field() {
    let base = scope("a");
    let request = request_value(&base);
    let mut other_holder = scope("a");
    other_holder.holder = token("b-holder");
    let mut other_remote = scope("a");
    other_remote.remote = token("b-remote");
    let mut other_object = scope("a");
    other_object.object = token("b-object");
    let cases = [
        (other_holder, notes(&["remote-clearance-wrong-request", "remote-clearance-wrong-peer"])),
        (other_remote, notes(&["remote-clearance-wrong-request", "remote-clearance-wrong-remote"])),
        (other_object, notes(&["remote-clearance-wrong-request"])),
    ];
    for (other, expected) in cases {
        let response = respond_to_request(&request_value(&other), &CLEAN).expect("response");
        let outcome = import_of(&request, &response.value);
        assert_eq!(outcome.import.decision, "deny");
        assert_eq!(outcome.clearance, None);
        assert_eq!(outcome.import.diagnostics, expected);
        assert_eq!(
            (outcome.import.peer_ref.as_str(), outcome.import.remote_ref.as_str()),
            (base.holder.as_str(), base.remote.as_str())
        );
    }
}

#[test]
fn expected_holder_and_remote_must_match_the_request() {
    let scope = scope("a");
    let request = request_value(&scope);
    let response = respond_to_request(&request, &CLEAN).expect("response").value;
    let elsewhere = token("elsewhere");
    let cases = [
        (Some(elsewhere.as_str()), None, notes(&["remote-clearance-expected-peer-mismatch"])),
        (None, Some(elsewhere.as_str()), notes(&["remote-clearance-expected-remote-mismatch"])),
        (Some(scope.holder.as_str()), Some(scope.remote.as_str()), Vec::new()),
    ];
    for (expected_peer_ref, expected_remote_ref, diagnostics) in cases {
        let terms = ImportTerms {
            request_value: &request,
            response_value: &response,
            expected_peer_ref,
            expected_remote_ref,
        };
        let outcome = import_remote_gc_clearance_response(&terms).expect("import");
        assert_eq!(outcome.clearance.is_some(), diagnostics.is_empty());
        assert_eq!(outcome.import.diagnostics, diagnostics);
    }
    let malformed = ImportTerms {
        request_value: &request,
        response_value: &response,
        expected_peer_ref: Some("x"),
        expected_remote_ref: None,
    };
    assert!(matches!(import_remote_gc_clearance_response(&malformed), Err(KernelError::View(_))));
}

#[test]
fn tampered_response_is_imported_as_a_denial_naming_the_failure() {
    let request = request_value(&scope("a"));
    let response = respond_to_request(&request, &CLEAN).expect("response").value;
    let forged = with_field(
        &response,
        RESPONSE_LABEL,
        6,
        1,
        tagged_ref(molten_preserves_core::view::FieldLabel("request"), &token("forged"), &request),
    );
    let deny = molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string("deny")]);
    let flipped = with_field(&response, RESPONSE_LABEL, 6, 2, deny);
    let cases = [
        (forged, "embedded remote clearance request ref mismatch"),
        (flipped, "remote clearance response decision does not match clearance"),
    ];
    for (tampered, message) in cases {
        assert_eq!(parse_remote_gc_clearance_response(&tampered), Err(denial(message)));
        let outcome = import_of(&request, &tampered);
        assert_eq!(outcome.clearance, None);
        let import = outcome.import;
        assert_eq!((import.decision.as_str(), import.clearance_ref.as_deref()), ("deny", None));
        assert_eq!(import.response_ref, molten_preserves_core::build::canonical_hash(&tampered));
        assert_eq!(import.request_ref, molten_preserves_core::build::canonical_hash(&request));
        assert_eq!(import.diagnostics, vec![format!("{TAMPERED_PREFIX}{message}")]);
        assert!(import.diagnostics[0].starts_with(TAMPERED_PREFIX));
    }
}

#[test]
fn response_and_embedded_parsers_deny_with_the_shell_messages() {
    let request = request_value(&scope("a"));
    let response = respond_to_request(&request, &CLEAN).expect("response");
    let clearance = response.clearance.clone();
    let foreign = respond_to_request(&request_value(&scope("b")), &CLEAN).expect("response").clearance;
    let parsed = parse_remote_gc_clearance_request(&request).expect("request");
    let response_shape = denial("expected <retention-remote-gc-clearance-response-v1 ...>");
    assert_eq!(parse_remote_gc_clearance_response(&request), Err(response_shape));
    let scope_mismatch = denial("remote clearance workflow scope mismatch");
    assert_eq!(validate_remote_gc_clearance_workflow_scope(&parsed, &foreign), Err(scope_mismatch.clone()));
    assert_eq!(remote_gc_clearance_response_value(&parsed, &foreign, "pass", &[]), Err(scope_mismatch));
    assert_eq!(validate_remote_gc_clearance_workflow_scope(&parsed, &clearance), Ok(()));
    let forged = tagged_ref(molten_preserves_core::view::FieldLabel("clearance"), &token("forged"), &clearance.value);
    assert_eq!(parse_embedded_remote_clearance(&forged), Err(denial("embedded remote clearance ref mismatch")));
    let genuine =
        tagged_ref(molten_preserves_core::view::FieldLabel("clearance"), &clearance.clearance_ref, &clearance.value);
    assert_eq!(parse_embedded_remote_clearance(&genuine), Ok(clearance));
    let import = import_of(&request, &response.value).import;
    let forged_import = tagged_ref(molten_preserves_core::view::FieldLabel("import"), &token("forged"), &import.value);
    let import_mismatch = denial("embedded remote clearance import ref mismatch");
    assert_eq!(parse_embedded_remote_clearance_import(&forged_import), Err(import_mismatch));
    let import_shape = denial("expected embedded remote clearance import");
    assert_eq!(parse_embedded_remote_clearance_import(&request), Err(import_shape));
    let embedded_request =
        tagged_ref(molten_preserves_core::view::FieldLabel("request"), &parsed.request_ref, &request);
    assert_eq!(parse_embedded_remote_clearance_request(&embedded_request), Ok(parsed));
}

#[test]
fn clearance_values_validate_decision_and_diagnostic_bounds() {
    let scope = scope("a");
    let too_many = vec!["note".to_string(); 129];
    let mut input = RemoteGcClearanceInput {
        decision: "maybe",
        requester_ref: &scope.requester,
        peer_ref: &scope.holder,
        object_ref: &scope.object,
        object_kind: "blob",
        retention_class: CLASS_EPHEMERAL_CACHE,
        action: ACTION_DELETE,
        remote_ref: &scope.remote,
        policy_ref: &scope.policy,
        authority_ref: &scope.authority,
        evidence_refs: &scope.evidence,
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    };
    assert_eq!(remote_gc_clearance_value(&input), Err(denial("unsupported retention admission decision maybe")));
    input.decision = "pass";
    let value = remote_gc_clearance_value(&input).expect("clearance value");
    let clearance = parse_remote_gc_clearance(&value).expect("clearance");
    assert_eq!(clearance.clearance_ref, molten_preserves_core::build::canonical_hash(&value));
    assert_eq!((clearance.decision.as_str(), clearance.is_current), ("pass", true));
    input.diagnostics = &too_many;
    assert!(matches!(remote_gc_clearance_value(&input), Err(KernelError::Bound(_))));
}

#[test]
fn stored_clearance_reads_back_and_failures_name_their_side() {
    let request = request_value(&scope("a"));
    let clearance = respond_to_request(&request, &CLEAN).expect("response").clearance;
    let mut store = MemoryStore::default();
    let reference = store.insert(Directory::RemoteClearances, &clearance.value);
    assert_eq!(read_remote_gc_clearance(&store, &reference), Ok(clearance));
    let missing = token("missing");
    assert_eq!(
        read_remote_gc_clearance(&store, &missing),
        Err(PortError::Store(format!("io error: missing remote-clearances/{missing}")))
    );
    assert!(matches!(read_remote_gc_clearance(&store, "x"), Err(PortError::Kernel(KernelError::View(_)))));
    store.insert_as(Directory::RemoteClearances, &missing, &request);
    assert_eq!(
        read_remote_gc_clearance(&store, &missing),
        Err(PortError::Kernel(denial("expected <retention-remote-gc-clearance-v1 ...>")))
    );
}
