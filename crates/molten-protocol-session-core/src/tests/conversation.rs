//! Installs, session operations, and lifecycle gates driven through a fixture projector.
//!
//! The fixture projector projects linear scripts exactly as the verified projection does, so the
//! request-response refs equal the refs the pre-extraction shell produced at `054b09732`.

use super::support::*;
use crate::conversation::*;

const RR_INSTALL: &str = "blake3:029dc9d37dd76f62d250a330d7e6a8265c4ad02a9550833ea2398a9bf6a37803";
const RR_GATE: &str = "blake3:f52e1ee6f368303e60994d762bc99e89ec63e5dcef59b280cdf47ddfe11560b1";
const RR_GATE_DENIED: &str = "blake3:fc1929d6b5295b55895cb43dd149e34b21bab0c9ab08a781e3d92fd5b2dcb4d8";

fn gate_input(lifecycle: &RequestResponseLifecycle) -> LifecycleGateInput {
    let ops = &lifecycle.operations;
    LifecycleGateInput {
        install_receipt: lifecycle.install.value.clone(),
        initial_states: lifecycle.initial_states.iter().map(|s| s.value.clone()).collect(),
        operation_receipts: ops.iter().map(|op| op.receipt.value.clone()).collect(),
        messages: ops.iter().filter_map(|op| op.message.as_ref().map(|m| m.value.clone())).collect(),
        next_states: ops.iter().filter_map(|op| op.next_state.as_ref().map(|s| s.value.clone())).collect(),
    }
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn request_response_lifecycle_keeps_its_canonical_refs_and_gates() {
    let lifecycle = request_response_lifecycle(&ScriptProjector).expect("lifecycle");
    assert_eq!(lifecycle.install.receipt_ref, RR_INSTALL);
    assert!(lifecycle.operations.iter().all(|operation| operation.decision == "pass"));
    let gate = gate_lifecycle(gate_input(&lifecycle), &ScriptProjector).expect("gate");
    assert_eq!(gate.decision, "pass");
    assert_eq!(gate.receipt_ref, RR_GATE);
    assert_eq!(gate.final_state_count, 2);
    let receipt = parse_lifecycle_gate_receipt(&gate.value).expect("gate receipt");
    assert_eq!(receipt.operation_refs.len(), 4);
    let mut missing = gate_input(&lifecycle);
    missing.next_states.pop();
    missing.messages.clear();
    let denied = gate_lifecycle(missing, &ScriptProjector).expect("denied gate");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.receipt_ref, RR_GATE_DENIED);
}

#[test]
fn a_projector_that_disagrees_with_the_install_denies_the_gate() {
    let lifecycle = request_response_lifecycle(&ScriptProjector).expect("lifecycle");
    let gate = gate_lifecycle(gate_input(&lifecycle), &TableProjector(None)).expect("gate");
    assert_eq!(gate.decision, "deny");
    assert!(
        gate.diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "protocol install receipt does not replay from manifest")
    );
    let rejected = install_exchange_manifest_value(&lifecycle.manifest_value, &TableProjector(None)).expect("install");
    assert_eq!(
        (rejected.decision.as_str(), rejected.diagnostics.as_slice()),
        ("deny", &["trellis projectability rejected protocol".to_string()][..])
    );
    let dialog = StartDialogInput {
        role: "client",
        session_id: "session:x",
        authority_refs: Vec::new(),
        resource_refs: Vec::new(),
    };
    assert!(start_dialog(&rejected, dialog).is_err());
}

#[test]
fn operations_off_the_projected_path_deny_without_a_next_state() {
    let lifecycle = request_response_lifecycle(&ScriptProjector).expect("lifecycle");
    let client = &lifecycle.initial_states[0];
    let gates = (vec![content_ref('a')], vec![content_ref('b')]);
    let wrong_label = send_exchange_message(SendStepInput {
        state: client.value.clone(),
        to_role: "server".to_string(),
        label: "response".to_string(),
        payload_tag: "response".to_string(),
        body_or_ref: molten_preserves_core::build::string("x"),
        authority_refs: gates.0.clone(),
        resource_refs: gates.1.clone(),
        evidence_refs: Vec::new(),
    })
    .expect("wrong label");
    assert_eq!(wrong_label.decision, "deny");
    assert!(wrong_label.next_state.is_none());
    let request = lifecycle.operations[0].message.clone().expect("request");
    let server_after = lifecycle.operations[1].next_state.clone().expect("server next");
    let replay = receive_exchange_message(ReceiveStepInput {
        state: server_after.value,
        message: request.value,
        authority_refs: gates.0,
        resource_refs: gates.1,
        carrier_refs: Vec::new(),
    })
    .expect("replay");
    assert_eq!(replay.decision, "deny");
    assert!(replay.receipt.diagnostics.iter().any(|d| d == "duplicate protocol message replay"));
}

#[test]
fn summaries_name_each_receipt_kind_and_refuse_other_records() {
    let lifecycle = request_response_lifecycle(&ScriptProjector).expect("lifecycle");
    let install = exchange_summary(&lifecycle.install.value).expect("install summary");
    assert!(install.starts_with(&format!("protocol install receipt ref={RR_INSTALL} decision=pass")));
    let operation = exchange_summary(&lifecycle.operations[0].receipt.value).expect("operation summary");
    assert!(operation.contains("operation=send"));
    let other = exchange_summary(&molten_preserves_core::build::string("x")).expect_err("not a receipt");
    assert_eq!(other.to_string(), "unsupported protocol summary record");
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[hegel::test(test_cases = 16)]
fn generated_linear_protocols_replay_through_the_gate(tc: hegel::TestCase) {
    let steps = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(4));
    let roles = ["client", "server"];
    let script = (0..steps)
        .map(|index| {
            comm(CommSpec {
                from_role: roles[index % 2],
                to_role: roles[(index + 1) % 2],
                label: "request",
                payload_tag: "request",
            })
        })
        .collect::<Vec<_>>();
    let payloads = vec![crate::manifest::PayloadInput {
        tag: "request".to_string(),
        schema_ref: content_ref('c'),
    }];
    let manifest = exchange_manifest_value(&ExchangeManifestInput {
        protocol_id: "proto:generated".to_string(),
        roles: names(&roles),
        labels: names(&["request"]),
        payloads,
        global: choreography_script_value(&script).expect("script"),
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        resource_refs: Vec::new(),
    })
    .expect("manifest");
    let install = install_exchange_manifest_value(&manifest, &ScriptProjector).expect("install");
    let gates = || (vec![content_ref('a')], vec![content_ref('b')]);
    let start = |role| {
        let (authority_refs, resource_refs) = gates();
        start_dialog(&install, StartDialogInput {
            role,
            session_id: "session:generated",
            authority_refs,
            resource_refs,
        })
    };
    let mut states = [start("client").expect("client"), start("server").expect("server")];
    let mut input = LifecycleGateInput {
        install_receipt: install.value.clone(),
        initial_states: states.iter().map(|state| state.value.clone()).collect(),
        operation_receipts: Vec::new(),
        messages: Vec::new(),
        next_states: Vec::new(),
    };
    for index in 0..steps {
        let (sender, receiver) = (index % 2, (index + 1) % 2);
        let sent = send_exchange_message(SendStepInput {
            state: states[sender].value.clone(),
            to_role: roles[receiver].to_string(),
            label: "request".to_string(),
            payload_tag: "request".to_string(),
            body_or_ref: molten_preserves_core::build::u64_value(u64::try_from(index).expect("step index")),
            authority_refs: gates().0,
            resource_refs: gates().1,
            evidence_refs: Vec::new(),
        })
        .expect("send");
        let message = sent.message.clone().expect("message");
        let received = receive_exchange_message(ReceiveStepInput {
            state: states[receiver].value.clone(),
            message: message.value.clone(),
            authority_refs: gates().0,
            resource_refs: gates().1,
            carrier_refs: Vec::new(),
        })
        .expect("receive");
        states[sender] = sent.next_state.clone().expect("sender next");
        states[receiver] = received.next_state.clone().expect("receiver next");
        input.operation_receipts.extend([sent.receipt.value.clone(), received.receipt.value.clone()]);
        input.messages.push(message.value);
        input.next_states.extend([states[sender].value.clone(), states[receiver].value.clone()]);
    }
    let gate = gate_lifecycle(input.clone(), &ScriptProjector).expect("gate");
    assert_eq!(gate.decision, "pass", "{:?}", gate.diagnostics);
    input.next_states.pop();
    let denied = gate_lifecycle(input, &ScriptProjector).expect("denied gate");
    assert_eq!(denied.decision, "deny");
}

fn payload() -> LocatedPayload {
    LocatedPayload {
        owner_role: "server".to_string(),
        payload_tag: "request".to_string(),
        payload_ref: content_ref('b'),
    }
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn payload_access_releases_the_ref_only_to_its_owner_with_evidence() {
    let payload = payload();
    let evidence = [content_ref('c')];
    let access = |local_role: &str, expected_payload_tag: &str, evidence_refs: &[String]| {
        evaluate_facade_payload_access(FacadePayloadAccessInput {
            payload: &payload,
            local_role,
            expected_payload_tag,
            evidence_refs,
        })
    };
    let granted = access("server", "request", &evidence).expect("owner access");
    assert_eq!(granted.decision, "pass");
    assert_eq!(granted.payload_ref, Some(payload.payload_ref.clone()));
    let denied = access("client", "response", &[]).expect("foreign access");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.payload_ref, None);
    assert_eq!(denied.diagnostics, vec![
        "protocol facade payload owner role mismatch".to_string(),
        "protocol facade payload tag mismatch".to_string(),
        "protocol facade payload access requires evidence".to_string(),
    ]);
    assert!(access("server", "request", &["blake3:short".to_string()]).is_err());
}

#[test]
fn dependency_boundary_reports_each_chorus_marker_case_insensitively() {
    let clean = DependencySources {
        cargo_manifest: "[dependencies]\nserde = \"1\"",
        cargo_lock: "",
    };
    assert!(facade_dependency_boundary_diagnostics(clean).is_empty());
    let dirty = DependencySources {
        cargo_manifest: "CHORUS_LIB = \"0.1\"",
        cargo_lock: "name = \"chorus-http\"",
    };
    assert_eq!(facade_dependency_boundary_diagnostics(dirty), vec![
        "protocol facade dependency boundary forbids ChoRus dependency marker chorus_lib".to_string(),
        "protocol facade dependency boundary forbids ChoRus dependency marker chorus-http".to_string(),
    ]);
}

/// Gates the request-response lifecycle with its first send receipt re-signed over `authority`
/// and `resource`; returns the forged receipt ref and the gate diagnostics.
fn forged_send_gate(authority: Vec<String>, resource: Vec<String>) -> (String, Vec<String>) {
    let lifecycle = request_response_lifecycle(&ScriptProjector).expect("lifecycle");
    let receipt = &lifecycle.operations[0].receipt;
    let forged = operation_receipt_value(&OperationReceiptValueInput {
        operation: &receipt.operation,
        decision: &receipt.decision,
        protocol_ref: &receipt.protocol_ref,
        session_id: &receipt.session_id,
        role: &receipt.role,
        prior_state_ref: &receipt.prior_state_ref,
        message_ref: receipt.message_ref.as_deref(),
        next_state_ref: receipt.next_state_ref.as_deref(),
        sequence: receipt.sequence,
        authority_refs: &authority,
        resource_refs: &resource,
        carrier_refs: &receipt.carrier_refs,
        diagnostics: &[],
    })
    .expect("forged receipt");
    let mut input = gate_input(&lifecycle);
    input.operation_receipts[0] = forged.clone();
    let gate = gate_lifecycle(input, &ScriptProjector).expect("gate");
    assert_eq!(gate.decision == "pass", gate.diagnostics.is_empty());
    (molten_preserves_core::build::canonical_hash(&forged), gate.diagnostics)
}

/// Each refusal of the send rerun's evidence split, as the shell reported it; the unforged
/// receipt reruns cleanly.
// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn forged_send_gate_refs_fail_the_rerun() {
    let (authority, resource) = (synthetic_ref("authority"), synthetic_ref("resource-run"));
    let cases = [
        (vec![authority.clone(); 3], vec![resource.clone()], "protocol message evidence is missing gate refs"),
        (
            vec![content_ref('f')],
            vec![resource.clone()],
            "protocol message evidence authority suffix mismatch",
        ),
        (
            vec![authority.clone()],
            vec![content_ref('f')],
            "protocol message evidence resource suffix mismatch",
        ),
    ];
    for (authority_refs, resource_refs, refusal) in cases {
        let (forged_ref, diagnostics) = forged_send_gate(authority_refs, resource_refs);
        let expected = format!("protocol operation {forged_ref} replay failed: invalid harness artifact: {refusal}");
        assert!(diagnostics.contains(&expected), "{diagnostics:?}");
    }
    assert_eq!(forged_send_gate(vec![authority], vec![resource]).1, Vec::<String>::new());
}
