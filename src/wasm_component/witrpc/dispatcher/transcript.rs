//! Canonical replayable transcript minting and diagnostic telemetry redaction verification for
//! `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

/// Mints a canonical `TranscriptRecord`, verifies it against its admitted execution plan via
/// `validate_replay`, and enforces redacted diagnostic-only telemetry attributes.
pub(super) fn seal_and_verify(
    plan: &molten_wasm_policy_core::witrpc::model::ExecutionPlan,
    sequence: u64,
    response_identity: molten_wasm_policy_core::witrpc::model::DualPayloadIdentity,
) -> Result<super::RecordedRpcTranscript, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let record = molten_wasm_policy_core::witrpc::model::TranscriptRecord {
        schema_id: molten_wasm_policy_core::witrpc::TRANSCRIPT_SCHEMA.to_string(),
        profile_id: plan.profile_id.clone(),
        plan_ref: plan.plan_ref.clone(),
        transport: plan.transport.clone(),
        caller_component_ref: plan.caller_component_ref.clone(),
        callee_component_ref: plan.callee_component_ref.clone(),
        wit_interface: plan.wit_interface.clone(),
        method_name: plan.method_name.clone(),
        call_shape: molten_wasm_policy_core::witrpc::model::CallShape::DeclaredUnary,
        request_identity: plan.request_identity.clone(),
        response_identity: Some(response_identity),
        resources: plan.resources.clone(),
        delivery: plan.delivery.clone(),
        retry_dedup: plan.retry_dedup.clone(),
        policy_ref: plan.policy_ref.clone(),
        authority_ref: plan.authority_ref.clone(),
        replay_context_ref: plan.replay_context_ref.clone(),
        sequence,
        outcome: molten_wasm_policy_core::witrpc::model::TranscriptOutcome::Completed,
        non_claims: molten_wasm_policy_core::witrpc::NON_CLAIMS.iter().map(|item| (*item).to_string()).collect(),
    };
    let transcript_ref = molten_wasm_policy_core::witrpc::transcript::r#ref(&record);
    molten_wasm_policy_core::witrpc::transcript::validate_replay(
        &molten_wasm_policy_core::witrpc::transcript::ReplayCheck {
            expected_plan: plan,
            recorded: &record,
            expected_sequence: sequence,
            expected_transcript_ref: &transcript_ref,
        },
    )?;
    let telemetry = vec![
        ("profile_id".to_string(), plan.profile_id.clone()),
        ("receipt_ref".to_string(), transcript_ref.clone()),
    ];
    molten_wasm_policy_core::witrpc::transcript::validate_telemetry_attributes(&telemetry, &transcript_ref)?;
    debug_assert!(!transcript_ref.is_empty());
    debug_assert_eq!(record.sequence, sequence);
    Ok(super::RecordedRpcTranscript { record, transcript_ref })
}
