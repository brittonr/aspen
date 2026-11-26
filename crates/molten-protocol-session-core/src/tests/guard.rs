//! Payload access stays role-scoped and evidence-bound; ChoRus markers stay out of the build.

use super::support::*;
use crate::guard::*;

fn payload() -> ProtocolLocatedPayload {
    ProtocolLocatedPayload {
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
    let granted = evaluate_protocol_facade_payload_access(ProtocolFacadePayloadAccessInput {
        payload: &payload,
        local_role: "server",
        expected_payload_tag: "request",
        evidence_refs: &evidence,
    })
    .expect("owner access");
    assert_eq!(granted.decision, "pass");
    assert_eq!(granted.payload_ref, Some(payload.payload_ref.clone()));
    let denied = evaluate_protocol_facade_payload_access(ProtocolFacadePayloadAccessInput {
        payload: &payload,
        local_role: "client",
        expected_payload_tag: "response",
        evidence_refs: &[],
    })
    .expect("foreign access");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.payload_ref, None);
    assert_eq!(denied.diagnostics, vec![
        "protocol facade payload owner role mismatch".to_string(),
        "protocol facade payload tag mismatch".to_string(),
        "protocol facade payload access requires evidence".to_string(),
    ]);
    let malformed = evaluate_protocol_facade_payload_access(ProtocolFacadePayloadAccessInput {
        payload: &payload,
        local_role: "server",
        expected_payload_tag: "request",
        evidence_refs: &["blake3:short".to_string()],
    });
    assert!(malformed.is_err());
}

#[test]
fn dependency_boundary_reports_each_chorus_marker_case_insensitively() {
    assert!(protocol_facade_dependency_boundary_diagnostics("[dependencies]\nserde = \"1\"", "").is_empty());
    let diagnostics = protocol_facade_dependency_boundary_diagnostics("CHORUS_LIB = \"0.1\"", "name = \"chorus-http\"");
    assert_eq!(diagnostics, vec![
        "protocol facade dependency boundary forbids ChoRus dependency marker chorus_lib".to_string(),
        "protocol facade dependency boundary forbids ChoRus dependency marker chorus-http".to_string(),
    ]);
}
