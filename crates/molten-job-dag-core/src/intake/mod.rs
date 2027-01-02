//! Job requests: output requests, transport-neutral sync requests, target-side admission and
//! execution requests, and blob-ref job submissions over content refs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod blobs;
mod carriage;
mod gate;
mod launch;
mod targets;

pub use blobs::*;
pub use carriage::*;
pub use gate::*;
pub use launch::*;
pub use targets::*;

pub use crate::codec::guards::validate_ref;
pub use crate::codec::guards::validate_request_materialization;
use crate::codec::*;
use crate::denial::*;
use crate::limits::*;

mod forms {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ArtifactContentRef {
        pub content_ref: String,
        pub size_bytes: u64,
        pub format: String,
        pub schema_ref: Option<String>,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct OutputRequestValueInput<'a> {
        pub dag_ref: &'a str,
        pub roots: &'a [String],
        pub materialization: &'a str,
        pub policy_refs: &'a [String],
        pub handler_profile_ref: Option<&'a str>,
        pub seed_config_ref: Option<&'a str>,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct SyncRequestValueInput<'a> {
        pub job_ref: &'a str,
        pub stage_ids: &'a [String],
        pub target_peer: &'a str,
        pub policy_refs: &'a [String],
        pub capability_refs: &'a [String],
        pub evidence_refs: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct AdmissionRequestValueInput<'a> {
        pub job_ref: &'a str,
        pub sync_ref: &'a str,
        pub stage_ids: &'a [String],
        pub target_peer: &'a str,
        pub policy_refs: &'a [String],
        pub capability_refs: &'a [String],
        pub evidence_refs: &'a [String],
        pub resource_refs: &'a [String],
    }

    #[derive(Debug, Clone, Copy)]
    pub struct ExecutionRequestValueInput<'a> {
        pub job_ref: &'a str,
        pub admission_ref: &'a str,
        pub stage_ids: &'a [String],
        pub target_peer: &'a str,
        pub storage_profile_ref: &'a str,
        pub cache_profile_ref: &'a str,
        pub chunk_profile_ref: &'a str,
        pub policy_refs: &'a [String],
        pub capability_refs: &'a [String],
        pub resource_refs: &'a [String],
    }

    #[derive(Debug, Clone)]
    pub struct BlobRefSubmissionValueInput<'a> {
        pub job_id: &'a str,
        pub operation_id: &'a str,
        pub executable: ArtifactContentRef,
        pub inputs: Vec<ArtifactContentRef>,
        pub output_mode: &'a str,
        pub input_schema_refs: &'a [String],
        pub output_schema_refs: &'a [String],
        pub effect_manifest_refs: &'a [String],
        pub handler_profile: &'a str,
        pub context_ref: &'a str,
        pub policy_refs: &'a [String],
        pub provenance_refs: &'a [String],
        pub evidence_refs: &'a [String],
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct OutputRequest<V = super::PackedValue> {
        pub request_ref: String,
        pub dag_ref: String,
        pub roots: Vec<String>,
        pub materialization: String,
        pub policy_refs: Vec<String>,
        pub handler_profile_ref: Option<String>,
        pub seed_config_ref: Option<String>,
        pub value: V,
    }
}

pub use self::forms::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRequest<V = PackedValue> {
    pub request_ref: String,
    pub job_ref: String,
    pub stage_ids: Vec<String>,
    pub target_peer: String,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionRequest<V = PackedValue> {
    pub request_ref: String,
    pub job_ref: String,
    pub sync_ref: String,
    pub stage_ids: Vec<String>,
    pub target_peer: String,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRequest<V = PackedValue> {
    pub request_ref: String,
    pub job_ref: String,
    pub admission_ref: String,
    pub target_peer: String,
    pub stage_ids: Vec<String>,
    pub storage_profile_ref: String,
    pub cache_profile_ref: String,
    pub chunk_profile_ref: String,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobRefSubmission<V = PackedValue> {
    pub submission_ref: String,
    pub job_id: String,
    pub operation_id: String,
    pub executable: ArtifactContentRef,
    pub inputs: Vec<ArtifactContentRef>,
    pub output_mode: String,
    pub input_schema_refs: Vec<String>,
    pub output_schema_refs: Vec<String>,
    pub effect_manifest_refs: Vec<String>,
    pub handler_profile: String,
    pub context_ref: String,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

revalue!(OutputRequest { request_ref, dag_ref, roots, materialization, policy_refs, handler_profile_ref, seed_config_ref } values { value });
revalue!(SyncRequest { request_ref, job_ref, stage_ids, target_peer, policy_refs, capability_refs, evidence_refs } values { value });
revalue!(AdmissionRequest {
    request_ref, job_ref, sync_ref, stage_ids, target_peer, policy_refs, capability_refs, evidence_refs, resource_refs
} values { value });
revalue!(ExecutionRequest {
    request_ref, job_ref, admission_ref, target_peer, stage_ids, storage_profile_ref, cache_profile_ref,
    chunk_profile_ref, policy_refs, capability_refs, resource_refs
} values { value });
revalue!(BlobRefSubmission {
    submission_ref, job_id, operation_id, executable, inputs, output_mode, input_schema_refs, output_schema_refs,
    effect_manifest_refs, handler_profile, context_ref, policy_refs, provenance_refs, evidence_refs
} values { value });
