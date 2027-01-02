//! The live workflow protocol keeps the refs the pre-extraction shell produced at `054b09732`:
//! its manifest, its Trellis-projected install receipt, the first handoff send receipt, and the
//! full six-operation gate over the inputs archived from the signed VM run of 2026-11-16.

/// The archived inputs are compiled into the test binary, so the test reads no ambient filesystem
/// path.
macro_rules! archived {
    ($name:literal) => {
        crate::codec::parse_text(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/.cairn/archive/2026-11-16-observe-real-vm-storage-denial/evidence/signed-vm-pass-20261116/live-control/",
            $name,
            ".preserves"
        )))
        .expect("archived value")
    };
}

fn test_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("protocol-test-ref", vec![
        molten_preserves_core::build::string(label),
    ]))
}

/// The archived run gated with no expected envelope, operation, or request refs and reported no
/// diagnostics, so replaying its five inputs must reproduce its receipt ref exactly.
// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn archived_signed_vm_workflow_gate_replays_to_its_recorded_receipt() {
    let (bundle, gate, apply, reconcile, ack) =
        (archived!("bundle"), archived!("gate"), archived!("apply"), archived!("reconcile"), archived!("ack"));
    let replayed = super::wire::handshake::gate_control_live_workflow_protocol(
        &super::vocabulary::bundling::ControlLiveWorkflowProtocolGateInput {
            bundle_value: &bundle,
            receipt_value: &gate,
            apply_receipt_value: &apply,
            reconcile_receipt_value: &reconcile,
            ack_value: &ack,
            expected_envelope_ref: None,
            expected_operation_ref: None,
            expected_request_ref: None,
        },
    )
    .expect("archived gate replay");
    assert_eq!(replayed.diagnostics, Vec::<String>::new());
    assert_eq!(replayed.decision, "pass");
    assert_eq!(replayed.receipt_ref, "blake3:54c316c077a41e74bcc9fc7e5113103398cdb30798b917485a681d21fa40039b");
    assert_eq!(replayed.receipt_value, archived!("protocol-gate"));
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn live_workflow_protocol_refs_match_the_pre_extraction_shell() {
    let manifest = super::wire::transcript::live_workflow_protocol_manifest_value().expect("live manifest");
    assert_eq!(
        molten_preserves_core::build::canonical_hash(&manifest),
        "blake3:f1fdb95640734c8c0c8b8bb72031a52ff530838831f759a7e668db5b773fe992"
    );
    let install = crate::conversation::install_protocol_manifest_value(&manifest).expect("live install");
    assert_eq!(install.receipt_ref, "blake3:325219dd121dde2966b45af2d2db41bf0ba724e90c9754c6b12fb7c0d8e07b08");
    let sender = crate::conversation::start_protocol_session(&install, crate::conversation::StartDialogInput {
        role: "sender",
        session_id: "session:live-baseline",
        authority_refs: vec![test_ref("authority")],
        resource_refs: vec![test_ref("resource")],
    })
    .expect("sender");
    let send = crate::conversation::send_protocol_message(crate::conversation::SendStepInput {
        state: sender.value,
        to_role: "receiver".to_string(),
        label: "bundle-handoff".to_string(),
        payload_tag: "workflow-bundle".to_string(),
        body_or_ref: molten_preserves_core::build::string(test_ref("bundle")),
        authority_refs: vec![test_ref("authority")],
        resource_refs: vec![test_ref("resource")],
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("live send");
    assert_eq!(send.decision, "pass");
    assert_eq!(send.receipt.receipt_ref, "blake3:8039bf0f977b548509370bc7f177803eeb4d8e466136430dc0854e2abe8935b9");
}
