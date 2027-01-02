//! Pre-effect admission planning and canonical denial-receipt minting for
//! `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

mod checks;

/// Mints a deterministic canonical denial receipt backed by packed Preserves BLAKE3 identity.
pub fn build_denial_receipt(
    class: super::model::DenialClass,
    detail: impl Into<alloc::string::String>,
) -> super::model::DenialReceipt {
    let detail = detail.into();
    let value = molten_preserves_core::build::record("fabric-wit-rpc-denial-receipt-v1", alloc::vec![
        molten_preserves_core::build::string(super::DENIAL_RECEIPT_SCHEMA),
        molten_preserves_core::build::string(class.as_str()),
        molten_preserves_core::build::string(&detail),
    ]);
    let receipt_ref =
        molten_preserves_core::identity::domain_value_ref(super::DENIAL_RECEIPT_DOMAIN, &value).into_string();
    super::model::DenialReceipt {
        schema_id: alloc::string::String::from(super::DENIAL_RECEIPT_SCHEMA),
        class,
        detail,
        receipt_ref,
    }
}

/// Evaluates all pre-effect admission invariants for a remote QUIC or local in-process
/// `molten-fabric-wit-rpc-v1` invocation, failing closed with a canonical denial receipt.
pub fn admit_call(
    request: &super::model::PlanRequest,
) -> core::result::Result<super::model::ExecutionPlan, super::model::DenialReceipt> {
    checks::validate_profile(&request.profile_id)?;
    checks::validate_transport(&request.transport)?;
    checks::validate_codec(request.codec)?;
    checks::validate_bundle("caller", &request.caller)?;
    checks::validate_bundle("callee", &request.callee)?;
    checks::validate_method_scope(&request.method_scope, &request.admitted_methods)?;
    checks::validate_authority(&request.authority)?;
    checks::validate_resources(&request.resources, &request.request_identity)?;
    checks::validate_delivery(&request.delivery)?;
    checks::validate_retry_dedup(&request.retry_dedup)?;
    if !crate::refs::valid_content_ref(&request.replay_context_ref) {
        return Err(build_denial_receipt(
            super::model::DenialClass::InvalidEvidenceRef,
            "replay_context_ref must be a canonical blake3 content ref",
        ));
    }
    let plan_ref = compute_plan_ref(request);
    debug_assert!(crate::refs::valid_content_ref(&request.replay_context_ref));
    debug_assert!(!plan_ref.is_empty());
    Ok(super::model::ExecutionPlan {
        profile_id: request.profile_id.clone(),
        plan_ref,
        transport: request.transport.clone(),
        caller_component_ref: request.caller.component_ref.clone(),
        callee_component_ref: request.callee.component_ref.clone(),
        wit_interface: request.method_scope.wit_interface.clone(),
        method_name: request.method_scope.method_name.clone(),
        request_identity: request.request_identity.clone(),
        resources: request.resources.clone(),
        delivery: request.delivery.clone(),
        retry_dedup: request.retry_dedup.clone(),
        policy_ref: request.authority.policy_ref.clone(),
        authority_ref: request.authority.ucan_token_ref.clone(),
        replay_context_ref: request.replay_context_ref.clone(),
    })
}

fn compute_plan_ref(request: &super::model::PlanRequest) -> alloc::string::String {
    let value = molten_preserves_core::build::record("fabric-wit-rpc-plan-v1", alloc::vec![
        molten_preserves_core::build::string(&request.profile_id),
        super::transcript::transport_value(&request.transport),
        molten_preserves_core::build::string(&request.caller.component_ref),
        molten_preserves_core::build::string(&request.callee.component_ref),
        molten_preserves_core::build::string(&request.method_scope.wit_interface),
        molten_preserves_core::build::string(&request.method_scope.method_name),
        molten_preserves_core::build::string(request.method_scope.call_shape.as_str()),
        super::transcript::dual_identity_value(&request.request_identity),
        super::transcript::resource_value(&request.resources),
        super::transcript::delivery_value(&request.delivery),
        super::transcript::retry_dedup_value(&request.retry_dedup),
        molten_preserves_core::build::string(&request.authority.policy_ref),
        molten_preserves_core::build::string(&request.authority.ucan_token_ref),
        molten_preserves_core::build::string(&request.replay_context_ref),
    ]);
    molten_preserves_core::identity::domain_value_ref(super::PLAN_REF_DOMAIN, &value).into_string()
}
