//! The live workflow protocol keeps the refs the pre-extraction shell produced at `054b09732`:
//! its manifest, its Trellis-projected install receipt, and the first handoff send receipt.

fn test_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("protocol-test-ref", vec![
        molten_preserves_core::build::string(label),
    ]))
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn live_workflow_protocol_refs_match_the_pre_extraction_shell() {
    let manifest = super::transcript::live_workflow_protocol_manifest_value().expect("live manifest");
    assert_eq!(
        molten_preserves_core::build::canonical_hash(&manifest),
        "blake3:f1fdb95640734c8c0c8b8bb72031a52ff530838831f759a7e668db5b773fe992"
    );
    let install = crate::protocol_session::install_protocol_manifest_value(&manifest).expect("live install");
    assert_eq!(install.receipt_ref, "blake3:325219dd121dde2966b45af2d2db41bf0ba724e90c9754c6b12fb7c0d8e07b08");
    let sender = crate::protocol_session::start_protocol_session(
        &install,
        "sender",
        "session:live-baseline",
        vec![test_ref("authority")],
        vec![test_ref("resource")],
    )
    .expect("sender");
    let send = crate::protocol_session::send_protocol_message(crate::protocol_session::ProtocolSendInput {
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
