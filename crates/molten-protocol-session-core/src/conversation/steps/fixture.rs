//! The canonical request-response protocol and its complete four-operation lifecycle.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type Result<T, E = crate::denial::KernelError> = crate::denial::Result<T, E>;
type CommInput = crate::manifest::CommInput;
type PayloadInput = crate::manifest::PayloadInput;

pub fn request_response_manifest_value() -> Result<Value> {
    let request_schema = synthetic_ref("request-schema");
    let response_schema = synthetic_ref("response-schema");
    let global = super::super::admit::choreography_script_value(&[
        comm(CommSpec {
            from_role: "client",
            to_role: "server",
            label: "request",
        }),
        comm(CommSpec {
            from_role: "server",
            to_role: "client",
            label: "response",
        }),
    ])?;
    let manifest = super::super::admit::exchange_manifest_value(&super::super::kinds::ExchangeManifestInput {
        protocol_id: "proto:request-response".to_string(),
        roles: vec!["client".to_string(), "server".to_string()],
        labels: vec!["request".to_string(), "response".to_string()],
        payloads: vec![
            PayloadInput {
                tag: "request".to_string(),
                schema_ref: request_schema,
            },
            PayloadInput {
                tag: "response".to_string(),
                schema_ref: response_schema,
            },
        ],
        global,
        policy_refs: vec![synthetic_ref("policy")],
        capability_refs: vec![synthetic_ref("capability")],
        resource_refs: vec![synthetic_ref("resource")],
    })?;
    debug_assert!(manifest.symbol_record_fields("protocol-manifest-v1", 10).is_some());
    debug_assert!(!canonical_hash(&manifest).is_empty());
    Ok(manifest)
}

/// Installs the request-response protocol through `projector` and runs the request and the
/// response through both roles.
pub fn request_response_lifecycle(
    projector: &impl crate::choreography::Projector,
) -> Result<super::super::kinds::RequestResponseLifecycle> {
    let manifest_value = request_response_manifest_value()?;
    let install = super::super::admit::install_exchange_manifest_value(&manifest_value, projector)?;
    let authority_ref = synthetic_ref("authority");
    let resource_ref = synthetic_ref("resource-run");
    let gates = || (vec![authority_ref.clone()], vec![resource_ref.clone()]);
    let start = |role: &str| {
        let (authority_refs, resource_refs) = gates();
        super::start_dialog(&install, super::StartDialogInput {
            role,
            session_id: "session:request-response:1",
            authority_refs,
            resource_refs,
        })
    };
    let client0 = start("client")?;
    let server0 = start("server")?;
    let request = Leg {
        to_role: "server",
        label: "request",
        body: "hello",
        evidence_ref: install.receipt_ref.clone(),
    };
    let send_request = send(&client0.value, request, gates())?;
    let request_message = super::required_message(&send_request)?;
    let receive_request = receive(&server0.value, &request_message.value, gates())?;
    let server1 = super::required_next_state(&receive_request)?;
    let response_evidence = receive_request.receipt.receipt_ref.clone();
    let response = Leg {
        to_role: "client",
        label: "response",
        body: "ok",
        evidence_ref: response_evidence,
    };
    let send_response = send(&server1.value, response, gates())?;
    let response_message = super::required_message(&send_response)?;
    let client1 = super::required_next_state(&send_request)?;
    let receive_response = receive(&client1.value, &response_message.value, gates())?;
    debug_assert_eq!(install.decision, "pass");
    debug_assert_eq!(receive_response.decision, "pass");
    Ok(super::super::kinds::RequestResponseLifecycle {
        manifest_value,
        install,
        initial_states: vec![client0, server0],
        operations: vec![send_request, receive_request, send_response, receive_response],
    })
}

struct CommSpec<'a> {
    from_role: &'a str,
    to_role: &'a str,
    label: &'a str,
}

fn comm(spec: CommSpec<'_>) -> CommInput {
    CommInput {
        from_role: spec.from_role.to_string(),
        to_role: spec.to_role.to_string(),
        label: spec.label.to_string(),
        payload_tag: spec.label.to_string(),
    }
}

/// One message the fixture sends: its receiver, label (also its payload tag), body, and evidence.
struct Leg<'a> {
    to_role: &'a str,
    label: &'a str,
    body: &'a str,
    evidence_ref: String,
}

fn send(
    state: &Value,
    leg: Leg<'_>,
    (authority_refs, resource_refs): (Vec<String>, Vec<String>),
) -> Result<super::super::kinds::OperationRun> {
    super::send_exchange_message(super::super::kinds::SendStepInput {
        state: state.clone(),
        to_role: leg.to_role.to_string(),
        label: leg.label.to_string(),
        payload_tag: leg.label.to_string(),
        body_or_ref: record("body", vec![string(leg.body)]),
        authority_refs,
        resource_refs,
        evidence_refs: vec![leg.evidence_ref],
    })
}

fn receive(
    state: &Value,
    message: &Value,
    (authority_refs, resource_refs): (Vec<String>, Vec<String>),
) -> Result<super::super::kinds::OperationRun> {
    super::receive_exchange_message(super::super::kinds::ReceiveStepInput {
        state: state.clone(),
        message: message.clone(),
        authority_refs,
        resource_refs,
        carrier_refs: Vec::new(),
    })
}

/// The canonical ref of a named fixture: `<protocol-fixture-ref label>`.
pub fn synthetic_ref(label: &str) -> String {
    canonical_hash(&record("protocol-fixture-ref", vec![string(label)]))
}
