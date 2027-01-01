//! Remote execution by reference: closure descriptors, execution requests, the receiver-side
//! closure plan (which dependencies it already holds and which it fetches), and the admission
//! receipt that binds fetched, hash-verified refs to the receiver's capability, policy,
//! provenance, source-gate and resource evidence.
//!
//! Record types are generic over the value type `V` of their carried values (closure descriptors,
//! arguments, and the canonical records themselves), `PackedValue` by default. The `molten` shell
//! instantiates them with its own value type and converts with `map_values`.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod ask;
mod entry;
mod fetchset;
mod manifest;

pub use ask::*;
pub use entry::*;
pub use fetchset::*;
pub use manifest::*;

use crate::codec::*;
use crate::denial::*;
use crate::limits::*;

mod wire {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    pub const REMOTE_EXECUTION_CLOSURE_DESCRIPTOR_SCHEMA: &str = "molten.remote-execution.closure-descriptor.v1";
    pub const REMOTE_EXECUTION_REQUEST_SCHEMA: &str = "molten.remote-execution.request.v1";
    pub const REMOTE_EXECUTION_CLOSURE_PLAN_SCHEMA: &str = "molten.remote-execution.closure-plan.v1";
    pub const REMOTE_EXECUTION_ADMISSION_RECEIPT_SCHEMA: &str = "molten.remote-execution.admission-receipt.v1";

    /// Fields of each record after its schema string.
    pub const REMOTE_EXECUTION_CLOSURE_DESCRIPTOR_FIELDS: u64 = 10;
    pub const REMOTE_EXECUTION_REQUEST_FIELDS: u64 = 15;
    pub const REMOTE_EXECUTION_CLOSURE_PLAN_FIELDS: u64 = 8;
    pub const REMOTE_EXECUTION_ADMISSION_RECEIPT_FIELDS: u64 = 12;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RemoteExecutionClosureDescriptorInput {
        pub root_artifact_ref: String,
        pub dependency_refs: Vec<String>,
        pub closure_digest_ref: Option<String>,
        pub artifact_kind: String,
        pub size_bound_ref: String,
        pub effect_manifest_ref: String,
        pub handler_profile: String,
        pub policy_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
        pub replay_nonce_ref: String,
    }
}

pub use self::wire::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionClosureDescriptor<V = PackedValue> {
    pub descriptor_ref: String,
    pub root_artifact_ref: String,
    pub dependency_refs: Vec<String>,
    pub closure_digest_ref: Option<String>,
    pub artifact_kind: String,
    pub size_bound_ref: String,
    pub effect_manifest_ref: String,
    pub handler_profile: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub replay_nonce_ref: String,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionRequestInput<V = PackedValue> {
    pub execution_id: String,
    pub root_artifact_ref: String,
    pub closure_descriptor: V,
    pub entrypoint_id: String,
    pub argument: V,
    pub effect_manifest_ref: String,
    pub handler_profile: String,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub reply_route_ref: String,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionRequest<V = PackedValue> {
    pub request_ref: String,
    pub execution_id: String,
    pub root_artifact_ref: String,
    pub closure_descriptor: RemoteExecutionClosureDescriptor<V>,
    pub entrypoint_id: String,
    pub argument: V,
    pub effect_manifest_ref: String,
    pub handler_profile: String,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub reply_route_ref: String,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionClosurePlanInput<V = PackedValue> {
    pub closure_descriptor: V,
    pub receiver_present_refs: Vec<String>,
    pub sender_payload_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionClosurePlan<V = PackedValue> {
    pub plan_ref: String,
    pub root_artifact_ref: String,
    pub dependency_refs: Vec<String>,
    pub already_present_refs: Vec<String>,
    pub missing_refs: Vec<String>,
    pub selected_fetch_refs: Vec<String>,
    pub sender_extra_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionAdmissionInput<V = PackedValue> {
    pub request: V,
    pub closure_plan: V,
    pub fetched_refs: Vec<String>,
    pub verified_artifact_refs: Vec<String>,
    pub admitted_capability_refs: Vec<String>,
    pub handler_profile_admission_ref: String,
    pub local_policy_refs: Vec<String>,
    pub provenance_receipt_refs: Vec<String>,
    pub source_gate_receipt_refs: Vec<String>,
    pub resource_receipt_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteExecutionAdmissionReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub decision: String,
    pub request_ref: String,
    pub execution_id: String,
    pub root_artifact_ref: String,
    pub closure_plan_ref: String,
    pub fetched_refs: Vec<String>,
    pub verified_artifact_refs: Vec<String>,
    pub handler_profile_admission_ref: String,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

revalue!(RemoteExecutionClosureDescriptor {
    descriptor_ref, root_artifact_ref, dependency_refs, closure_digest_ref, artifact_kind, size_bound_ref,
    effect_manifest_ref, handler_profile, policy_refs, evidence_refs, replay_nonce_ref
} values { value });

revalue!(RemoteExecutionRequestInput {
    execution_id, root_artifact_ref, entrypoint_id, effect_manifest_ref, handler_profile, capability_refs,
    policy_refs, provenance_refs, source_gate_refs, resource_refs, reply_route_ref, evidence_refs
} values { closure_descriptor, argument });

revalue!(RemoteExecutionClosurePlanInput { receiver_present_refs, sender_payload_refs } values { closure_descriptor });

revalue!(RemoteExecutionClosurePlan {
    plan_ref, root_artifact_ref, dependency_refs, already_present_refs, missing_refs, selected_fetch_refs,
    sender_extra_refs, diagnostics
} values { value });

revalue!(RemoteExecutionAdmissionInput {
    fetched_refs, verified_artifact_refs, admitted_capability_refs, handler_profile_admission_ref,
    local_policy_refs, provenance_receipt_refs, source_gate_receipt_refs, resource_receipt_refs, evidence_refs
} values { request, closure_plan });

revalue!(RemoteExecutionAdmissionReceipt {
    receipt_ref, decision, request_ref, execution_id, root_artifact_ref, closure_plan_ref, fetched_refs,
    verified_artifact_refs, handler_profile_admission_ref, diagnostics, evidence_refs
} values { value });

impl<V> RemoteExecutionRequest<V> {
    /// The same request carrying its closure descriptor, argument and value converted by `convert`.
    pub fn map_values<W, E>(
        self,
        convert: &mut impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<RemoteExecutionRequest<W>, E> {
        Ok(RemoteExecutionRequest {
            request_ref: self.request_ref,
            execution_id: self.execution_id,
            root_artifact_ref: self.root_artifact_ref,
            closure_descriptor: self.closure_descriptor.map_values(convert)?,
            entrypoint_id: self.entrypoint_id,
            argument: convert(self.argument)?,
            effect_manifest_ref: self.effect_manifest_ref,
            handler_profile: self.handler_profile,
            capability_refs: self.capability_refs,
            policy_refs: self.policy_refs,
            provenance_refs: self.provenance_refs,
            source_gate_refs: self.source_gate_refs,
            resource_refs: self.resource_refs,
            reply_route_ref: self.reply_route_ref,
            evidence_refs: self.evidence_refs,
            value: convert(self.value)?,
        })
    }
}
