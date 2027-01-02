// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! The live workflow record: pass, transport and import denials, and parse-time binding denials.

use super::*;
use crate::peer::relay::*;

/// One request, the response to it, and the requester's import of that response.
struct Exchange {
    request: PackedValue,
    response: PackedValue,
    import: PackedValue,
}

fn exchange(scope: &Scope, terms: &ResponseTerms<'_>) -> Exchange {
    let request = request_value(scope);
    let response = respond_to_request(&request, terms).expect("response").value;
    let import = import_of(&request, &response).import.value;
    Exchange {
        request,
        response,
        import,
    }
}

fn receipts() -> Vec<String> {
    (0..8).map(|index| token(&format!("live-receipt-{index}"))).collect()
}

fn live_input<'a>(
    exchange: &'a Exchange,
    receipts: &'a [String],
    transport: &'a [String],
) -> RemoteGcClearanceLiveWorkflowValueInput<'a> {
    RemoteGcClearanceLiveWorkflowValueInput {
        request_value: &exchange.request,
        response_value: &exchange.response,
        import_value: &exchange.import,
        request_control_ref: &receipts[0],
        request_publish_ref: &receipts[1],
        request_receive_ref: &receipts[2],
        request_ingress_ref: &receipts[3],
        response_control_ref: &receipts[4],
        response_publish_ref: &receipts[5],
        response_receive_ref: &receipts[6],
        response_ingress_ref: &receipts[7],
        transport_diagnostics: transport,
    }
}

fn workflow_of(exchange: &Exchange, receipts: &[String], transport: &[String]) -> RemoteGcClearanceLiveWorkflow {
    let value = remote_gc_clearance_live_workflow_value(&live_input(exchange, receipts, transport)).expect("value");
    parse_remote_gc_clearance_live_workflow(&value).expect("workflow")
}

#[test]
fn live_workflow_passes_when_transport_response_and_import_agree() {
    let scope = scope("a");
    let exchanged = exchange(&scope, &CLEAN);
    let receipts = receipts();
    let workflow = workflow_of(&exchanged, &receipts, &[]);
    let import = parse_remote_gc_clearance_import(&exchanged.import).expect("import");
    assert_eq!(workflow.decision, "pass");
    assert_eq!(workflow.workflow_ref, molten_preserves_core::build::canonical_hash(&workflow.value));
    assert_eq!(workflow.request_ref, molten_preserves_core::build::canonical_hash(&exchanged.request));
    assert_eq!(workflow.response_ref, molten_preserves_core::build::canonical_hash(&exchanged.response));
    assert_eq!((&workflow.import_ref, &workflow.clearance_ref), (&import.import_ref, &import.clearance_ref));
    assert!(workflow.clearance_ref.is_some());
    assert_eq!((&workflow.peer_ref, &workflow.remote_ref), (&scope.holder, &scope.remote));
    assert_eq!(workflow.request_live_refs, receipts[..4].to_vec());
    assert_eq!(workflow.response_live_refs, receipts[4..].to_vec());
    assert!(workflow.diagnostics.is_empty());
}

#[test]
fn live_workflow_denies_on_transport_response_and_import_diagnostics() {
    let receipts = receipts();
    let clean = exchange(&scope("a"), &CLEAN);
    let transport = notes(&["transport-delayed"]);
    let workflow = workflow_of(&clean, &receipts, &transport);
    assert_eq!((workflow.decision.as_str(), &workflow.diagnostics), ("deny", &transport));
    let stale = exchange(&scope("a"), &ResponseTerms {
        is_current: false,
        ..CLEAN
    });
    let workflow = workflow_of(&stale, &receipts, &[]);
    assert_eq!((workflow.decision.as_str(), workflow.clearance_ref.as_deref()), ("deny", None));
    let expected = notes(&[
        "remote-clearance-live-response-not-pass",
        "remote-clearance-live-import-deny",
        "remote-clearance-response-not-pass",
        "remote-clearance-not-pass",
        "remote-clearance-stale",
        "remote-clearance-stale",
    ]);
    assert_eq!(workflow.diagnostics, expected);
    let mut bad_receipts = receipts.clone();
    bad_receipts[0] = "x".to_string();
    let malformed = remote_gc_clearance_live_workflow_value(&live_input(&clean, &bad_receipts, &[]));
    assert!(matches!(malformed, Err(KernelError::View(_))));
}

#[test]
fn live_workflow_flags_a_tampered_response_and_the_import_of_another() {
    let receipts = receipts();
    let mut tampered = exchange(&scope("a"), &CLEAN);
    let forged_ref =
        tagged_ref(molten_preserves_core::view::FieldLabel("request"), &token("forged"), &tampered.request);
    tampered.response = with_field(&tampered.response, RESPONSE_LABEL, 6, 1, forged_ref);
    let workflow = workflow_of(&tampered, &receipts, &[]);
    assert_eq!(workflow.decision, "deny");
    assert_eq!(workflow.response_ref, molten_preserves_core::build::canonical_hash(&tampered.response));
    let expected = notes(&[
        "remote-clearance-live-tampered-response:invalid harness artifact: embedded remote clearance request ref \
         mismatch",
        "remote-clearance-live-import-wrong-response",
    ]);
    assert_eq!(workflow.diagnostics, expected);
}

#[test]
fn live_workflow_parse_rejects_a_pass_with_an_unbound_response_or_import() {
    let receipts = receipts();
    let own = exchange(&scope("a"), &CLEAN);
    let foreign = exchange(&scope("b"), &CLEAN);
    let pass = molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string("pass")]);
    let cases = [
        (
            Exchange {
                request: own.request.clone(),
                response: own.response.clone(),
                import: foreign.import.clone(),
            },
            "retention remote clearance live workflow pass import binding mismatch",
        ),
        (
            Exchange {
                request: own.request.clone(),
                response: foreign.response.clone(),
                import: own.import.clone(),
            },
            "retention remote clearance live workflow pass response request mismatch",
        ),
    ];
    for (mixed, message) in cases {
        let denied = workflow_of(&mixed, &receipts, &[]);
        assert_eq!(denied.decision, "deny");
        let forged = with_field(&denied.value, WORKFLOW_LABEL, 10, 1, pass.clone());
        assert_eq!(parse_remote_gc_clearance_live_workflow(&forged), Err(denial(message)));
    }
    let workflow = workflow_of(&own, &receipts, &[]);
    let shape = denial("expected <retention-remote-gc-clearance-live-workflow-v1 ...>");
    assert_eq!(parse_remote_gc_clearance_live_workflow(&own.request), Err(shape));
    assert_eq!(parse_remote_gc_clearance_live_workflow(&workflow.value), Ok(workflow));
}
