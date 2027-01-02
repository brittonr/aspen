#[path = "install/model.rs"]
mod model;
#[path = "install/ops.rs"]
mod ops;

pub use self::model::*;
pub use self::ops::*;
use super::super::*;

pub(in super::super) struct InstallPayload {
    pub(in super::super) payload_bytes: Vec<u8>,
    pub(in super::super) payload_ref: ArtifactPayloadRef,
    pub(in super::super) chunk_receipt_ref: Option<String>,
}

pub(in super::super) fn prepare_install_payload(
    root: &CapabilityArtifactRoot,
    payload: &IoValue,
    chunk_store: &impl ArtifactChunkStore,
) -> Result<InstallPayload> {
    let payload_bytes = canonical_bytes(payload)?;
    let payload_value_ref = canonical_hash(payload)?;
    let (payload_ref, chunk_receipt_ref) = if payload_bytes.len() <= INLINE_PAYLOAD_LIMIT {
        (
            ArtifactPayloadRef::Inline {
                value_ref: payload_value_ref,
                length_bytes: payload_bytes.len() as u64,
            },
            None,
        )
    } else {
        let put = put_payload_bytes(root, &payload_bytes, chunk_store)?;
        (
            ArtifactPayloadRef::ContentRef {
                manifest_ref: put.manifest_ref,
                length_bytes: payload_bytes.len() as u64,
            },
            Some(canonical_hash(&put.receipt_value)?),
        )
    };
    debug_assert!(!payload_bytes.is_empty());
    debug_assert_eq!(chunk_receipt_ref.is_some(), payload_bytes.len() > INLINE_PAYLOAD_LIMIT);
    Ok(InstallPayload {
        payload_bytes,
        payload_ref,
        chunk_receipt_ref,
    })
}

pub(in super::super) fn build_install_artifact(
    input: &ArtifactInstallInput,
    payload_ref: &ArtifactPayloadRef,
) -> Result<ArtifactRecord> {
    let value = artifact_value(ArtifactValueInput {
        kind: &input.kind,
        payload: payload_ref,
        schema_refs: &input.schema_refs,
        dependency_refs: &input.dependency_refs,
        effect_manifest_ref: input.effect_manifest_ref.as_deref(),
        policy_refs: &input.policy_refs,
        evidence_refs: &input.evidence_refs,
    })?;
    parse_artifact_value(&value)
}

pub(in super::super) fn install_decision(missing_dependencies: &[String]) -> &'static str {
    if missing_dependencies.is_empty() {
        "pass"
    } else {
        "deny"
    }
}
