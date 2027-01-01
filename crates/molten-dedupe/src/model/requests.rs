use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckInput<'a> {
    pub root: &'a std::path::Path,
    pub scope_profile: &'a str,
    pub scope_ref: &'a str,
    pub producer: &'a str,
    pub consumer: &'a str,
    pub sequence: u64,
    pub intent: &'a str,
    pub payload_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub semantic_result_ref: Option<&'a str>,
    pub gap_policy: GapPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckRequest<'a> {
    pub scope_profile: &'a str,
    pub scope_ref: &'a str,
    pub producer: &'a str,
    pub consumer: &'a str,
    pub sequence: u64,
    pub intent: &'a str,
    pub payload_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub semantic_result_ref: Option<&'a str>,
    pub gap_policy: GapPolicy,
}

#[derive(Debug)]
pub struct CapabilityCheckInput<'a> {
    pub root: &'a molten_local_materialization::local_store::DeliveryStoreRoot,
    pub request: CheckRequest<'a>,
}

impl<'a> CheckInput<'a> {
    pub(crate) fn request(&self) -> CheckRequest<'a> {
        CheckRequest {
            scope_profile: self.scope_profile,
            scope_ref: self.scope_ref,
            producer: self.producer,
            consumer: self.consumer,
            sequence: self.sequence,
            intent: self.intent,
            payload_ref: self.payload_ref,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
            semantic_result_ref: self.semantic_result_ref,
            gap_policy: self.gap_policy,
        }
    }
}

/// The operation-id record, derived by `molten_coordination_core::dedup`.
pub fn operation_id_value(input: &OperationIdInput) -> Result<IoValue> {
    let value = molten_coordination_core::dedup::operation_id_value(input).map_err(Failure::from_kernel)?;
    molten_preserves_shell::iovalue_from_packed(&value)
}

pub fn derive_operation_id(input: OperationIdInput) -> Result<OperationId> {
    let derived = molten_coordination_core::dedup::derive_operation_id(input).map_err(Failure::from_kernel)?;
    let value = molten_preserves_shell::iovalue_from_packed(&derived.value)?;
    let input = derived.input;
    Ok(OperationId {
        operation_ref: derived.operation_ref,
        scope_ref: input.scope_ref,
        producer: input.producer,
        consumer: input.consumer,
        sequence: input.sequence,
        intent: input.intent,
        payload_ref: input.payload_ref,
        policy_refs: input.policy_refs,
        value,
    })
}
