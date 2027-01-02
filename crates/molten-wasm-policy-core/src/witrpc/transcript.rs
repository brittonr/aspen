//! Canonical packed Preserves transcript identity, offline replay validation, and diagnostic-only
//! telemetry redaction checks for `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

/// Input bundle for validating one recorded transcript step during offline replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayCheck<'a> {
    pub expected_plan: &'a super::model::ExecutionPlan,
    pub recorded: &'a super::model::TranscriptRecord,
    pub expected_sequence: u64,
    pub expected_transcript_ref: &'a str,
}

/// Encodes `record` as its canonical packed Preserves value.
pub fn canonical_value(record: &super::model::TranscriptRecord) -> molten_preserves_core::model::PackedValue {
    let response_value = match &record.response_identity {
        None => {
            molten_preserves_core::build::record(molten_preserves_core::identity::NONE_LABEL, alloc::vec::Vec::new())
        }
        Some(identity) => {
            molten_preserves_core::build::record(molten_preserves_core::identity::SOME_LABEL, alloc::vec![
                dual_identity_value(identity)
            ])
        }
    };
    debug_assert!(!record.schema_id.is_empty());
    debug_assert!(!record.profile_id.is_empty());
    molten_preserves_core::build::record("fabric-wit-rpc-transcript-v1", alloc::vec![
        molten_preserves_core::build::string(&record.schema_id),
        molten_preserves_core::build::string(&record.profile_id),
        molten_preserves_core::build::string(&record.plan_ref),
        transport_value(&record.transport),
        molten_preserves_core::build::string(&record.caller_component_ref),
        molten_preserves_core::build::string(&record.callee_component_ref),
        molten_preserves_core::build::string(&record.wit_interface),
        molten_preserves_core::build::string(&record.method_name),
        molten_preserves_core::build::string(record.call_shape.as_str()),
        dual_identity_value(&record.request_identity),
        response_value,
        resource_value(&record.resources),
        delivery_value(&record.delivery),
        retry_dedup_value(&record.retry_dedup),
        molten_preserves_core::build::string(&record.policy_ref),
        molten_preserves_core::build::string(&record.authority_ref),
        molten_preserves_core::build::string(&record.replay_context_ref),
        molten_preserves_core::build::u64_value(record.sequence),
        molten_preserves_core::build::string(record.outcome.as_str()),
        molten_preserves_core::build::refs_sequence(&record.non_claims),
    ])
}

/// Computes the canonical domain-separated BLAKE3 identity over `record`.
pub fn r#ref(record: &super::model::TranscriptRecord) -> alloc::string::String {
    let value = canonical_value(record);
    molten_preserves_core::identity::domain_value_ref(super::TRANSCRIPT_REF_DOMAIN, &value).into_string()
}

/// Validates a recorded transcript against its independently derived plan, sequence, and ref.
pub fn validate_replay(check: &ReplayCheck<'_>) -> core::result::Result<(), super::model::DenialReceipt> {
    let computed_ref = r#ref(check.recorded);
    if computed_ref != check.expected_transcript_ref {
        return Err(super::planning::build_denial_receipt(
            super::model::DenialClass::TranscriptTampered,
            "recorded transcript digest does not match expected canonical transcript_ref",
        ));
    }
    if check.recorded.schema_id != super::TRANSCRIPT_SCHEMA {
        return Err(super::planning::build_denial_receipt(
            super::model::DenialClass::TranscriptBindingMismatch,
            "transcript schema_id drifted",
        ));
    }
    if check.recorded.sequence != check.expected_sequence {
        return Err(super::planning::build_denial_receipt(
            super::model::DenialClass::TranscriptSequenceMismatch,
            alloc::format!(
                "reordered transcript: expected sequence {}, got {}",
                check.expected_sequence,
                check.recorded.sequence
            ),
        ));
    }
    debug_assert_eq!(computed_ref, check.expected_transcript_ref);
    debug_assert_eq!(check.recorded.sequence, check.expected_sequence);
    validate_plan_agreement(check.expected_plan, check.recorded)?;
    validate_response_and_non_claims(check.expected_plan, check.recorded)
}

/// Validates diagnostic-only redacted telemetry attributes, rejecting secrets/PII and mismatched
/// receipt references.
pub fn validate_telemetry_attributes(
    attributes: &[(alloc::string::String, alloc::string::String)],
    expected_receipt_ref: &str,
) -> core::result::Result<(), super::model::DenialReceipt> {
    let is_within_count = u32::try_from(attributes.len()).is_ok_and(|count| count <= super::MAX_TELEMETRY_ATTRIBUTES);
    if !is_within_count {
        return Err(super::planning::build_denial_receipt(
            super::model::DenialClass::TelemetryRedactionDenied,
            "telemetry attribute count exceeds maximum ceiling",
        ));
    }
    for (key, value) in attributes {
        let lower = key.to_ascii_lowercase();
        if super::FORBIDDEN_TELEMETRY_KEYS.contains(&lower.as_str()) {
            return Err(super::planning::build_denial_receipt(
                super::model::DenialClass::TelemetryRedactionDenied,
                alloc::format!("forbidden telemetry attribute {key} denied by redaction policy"),
            ));
        }
        let is_within_bytes = u64::try_from(value.len()).is_ok_and(|len| len <= super::MAX_TELEMETRY_VALUE_BYTES);
        if !is_within_bytes {
            return Err(super::planning::build_denial_receipt(
                super::model::DenialClass::TelemetryRedactionDenied,
                alloc::format!("telemetry attribute {key} exceeds maximum value byte bound"),
            ));
        }
        if lower == "receipt_ref" && value != expected_receipt_ref {
            return Err(super::planning::build_denial_receipt(
                super::model::DenialClass::TelemetryRedactionDenied,
                "telemetry receipt_ref attribute does not match canonical receipt",
            ));
        }
    }
    debug_assert!(is_within_count);
    debug_assert!(!expected_receipt_ref.is_empty());
    Ok(())
}

fn validate_plan_agreement(
    plan: &super::model::ExecutionPlan,
    recorded: &super::model::TranscriptRecord,
) -> core::result::Result<(), super::model::DenialReceipt> {
    let is_matching = recorded.profile_id == plan.profile_id
        && recorded.plan_ref == plan.plan_ref
        && recorded.transport == plan.transport
        && recorded.caller_component_ref == plan.caller_component_ref
        && recorded.callee_component_ref == plan.callee_component_ref
        && recorded.wit_interface == plan.wit_interface
        && recorded.method_name == plan.method_name
        && recorded.call_shape == super::model::CallShape::DeclaredUnary
        && recorded.request_identity == plan.request_identity
        && recorded.resources == plan.resources
        && recorded.delivery == plan.delivery
        && recorded.retry_dedup == plan.retry_dedup
        && recorded.policy_ref == plan.policy_ref
        && recorded.authority_ref == plan.authority_ref
        && recorded.replay_context_ref == plan.replay_context_ref;
    if !is_matching {
        return Err(super::planning::build_denial_receipt(
            super::model::DenialClass::TranscriptBindingMismatch,
            "recorded transcript diverges from admitted plan bindings",
        ));
    }
    debug_assert_eq!(recorded.plan_ref, plan.plan_ref);
    debug_assert_eq!(recorded.call_shape, super::model::CallShape::DeclaredUnary);
    Ok(())
}

fn validate_response_and_non_claims(
    plan: &super::model::ExecutionPlan,
    recorded: &super::model::TranscriptRecord,
) -> core::result::Result<(), super::model::DenialReceipt> {
    match (recorded.outcome, &recorded.response_identity) {
        (super::model::TranscriptOutcome::Completed, Some(response)) => {
            if !crate::refs::valid_content_ref(&response.wit_wire_digest_ref)
                || !crate::refs::valid_content_ref(&response.preserves_ref)
                || response.payload_bytes > plan.resources.max_response_bytes
            {
                return Err(super::planning::build_denial_receipt(
                    super::model::DenialClass::TranscriptBindingMismatch,
                    "completed transcript carries invalid or over-bound response dual identity",
                ));
            }
        }
        (super::model::TranscriptOutcome::Completed, None) => {
            return Err(super::planning::build_denial_receipt(
                super::model::DenialClass::TranscriptBindingMismatch,
                "completed transcript must retain dual response identity",
            ));
        }
        (super::model::TranscriptOutcome::Denied | super::model::TranscriptOutcome::Uncertain, Some(_)) => {
            return Err(super::planning::build_denial_receipt(
                super::model::DenialClass::TranscriptBindingMismatch,
                "denied or uncertain transcript must not carry a completed response identity",
            ));
        }
        (super::model::TranscriptOutcome::Denied | super::model::TranscriptOutcome::Uncertain, None) => {}
    }
    let has_non_claims = recorded.non_claims.len() == super::NON_CLAIMS.len()
        && recorded
            .non_claims
            .iter()
            .zip(super::NON_CLAIMS.iter())
            .all(|(actual, expected)| actual == expected);
    if !has_non_claims {
        return Err(super::planning::build_denial_receipt(
            super::model::DenialClass::TranscriptBindingMismatch,
            "transcript non_claims do not match reviewed non-claim set",
        ));
    }
    debug_assert!(has_non_claims);
    debug_assert_eq!(recorded.non_claims.len(), super::NON_CLAIMS.len());
    Ok(())
}

pub(super) fn transport_value(
    transport: &super::model::TransportProvenance,
) -> molten_preserves_core::model::PackedValue {
    match transport {
        super::model::TransportProvenance::RemoteQuic {
            alpn,
            stream_discriminator,
            caller_endpoint_id,
            callee_endpoint_id,
            session_ref,
            generation,
            is_zero_rtt,
        } => molten_preserves_core::build::record("remote-quic", alloc::vec![
            molten_preserves_core::build::string(alpn),
            molten_preserves_core::model::PackedValue::ByteString(stream_discriminator.to_vec()),
            molten_preserves_core::build::string(caller_endpoint_id),
            molten_preserves_core::build::string(callee_endpoint_id),
            molten_preserves_core::build::string(session_ref),
            molten_preserves_core::build::u64_value(*generation),
            molten_preserves_core::build::bool_value(molten_preserves_core::build::BooleanAtom::from(*is_zero_rtt)),
        ]),
        super::model::TransportProvenance::LocalInProcess {
            caller_instance_id,
            callee_instance_id,
            channel_ref,
            generation,
        } => molten_preserves_core::build::record("local-in-process", alloc::vec![
            molten_preserves_core::build::string(caller_instance_id),
            molten_preserves_core::build::string(callee_instance_id),
            molten_preserves_core::build::string(channel_ref),
            molten_preserves_core::build::u64_value(*generation),
        ]),
    }
}

pub(super) fn dual_identity_value(
    identity: &super::model::DualPayloadIdentity,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("dual-payload-identity", alloc::vec![
        molten_preserves_core::build::string(&identity.wit_wire_digest_ref),
        molten_preserves_core::build::string(&identity.preserves_ref),
        molten_preserves_core::build::u64_value(identity.payload_bytes),
    ])
}

pub(super) fn resource_value(resources: &super::model::ResourceBinding) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("resource-binding", alloc::vec![
        molten_preserves_core::build::string(&resources.resource_ref),
        molten_preserves_core::build::u64_value(resources.max_request_bytes),
        molten_preserves_core::build::u64_value(resources.max_response_bytes),
        molten_preserves_core::build::u64_value(resources.max_fuel),
    ])
}

pub(super) fn delivery_value(delivery: &super::model::DeliveryBinding) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("delivery-binding", alloc::vec![
        molten_preserves_core::build::string(&delivery.delivery_mode),
        molten_preserves_core::build::u64_value(delivery.logical_deadline_ms),
        molten_preserves_core::build::u64_value(u64::from(delivery.max_concurrent_streams)),
    ])
}

pub(super) fn retry_dedup_value(
    retry_dedup: &super::model::RetryDedupContext,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("retry-dedup-context", alloc::vec![
        molten_preserves_core::build::string(&retry_dedup.operation_id),
        molten_preserves_core::build::string(&retry_dedup.invocation_id),
        molten_preserves_core::build::string(&retry_dedup.dedup_key_ref),
        molten_preserves_core::build::u64_value(u64::from(retry_dedup.max_automatic_retries)),
    ])
}
