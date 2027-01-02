mod codec;
mod ops;

pub use self::codec::*;
pub use self::ops::*;
use super::super::*;

pub(in super::super) fn commit_install(
    root: &CapabilityArtifactRoot,
    artifact: &ArtifactRecord,
    payload_bytes: &[u8],
    receipt_value: &IoValue,
    should_store_artifact: bool,
) -> Result<()> {
    let db = ensure_index_tables(root)?;
    let write_txn = db.begin_write().map_err(index_error)?;
    if should_store_artifact {
        store_artifact_in_tx(&write_txn, artifact, payload_bytes)?;
    }
    store_receipt_in_tx(&write_txn, receipt_value)?;
    write_txn.commit().map_err(index_error)
}

pub(in super::super) struct NormalizedDependencyEdges {
    pub(in super::super) edges: Vec<ArtifactDependencyEdge>,
    pub(in super::super) duplicate_refs: Vec<String>,
}

pub(in super::super) struct DependencyTargetInput<'a> {
    pub(in super::super) target_ref: &'a str,
    pub(in super::super) target_kind: &'a str,
    pub(in super::super) relation: &'a str,
    pub(in super::super) required: bool,
    pub(in super::super) evidence_refs: &'a [String],
}

pub(in super::super) fn push_dependency_edge(
    edges: &mut impl molten_preserves_core::bounded::VecSink<ArtifactDependencyEdge>,
    artifact: &ArtifactRecord,
    input: DependencyTargetInput<'_>,
) -> Result<()> {
    let DependencyTargetInput {
        target_ref,
        target_kind,
        relation,
        required,
        evidence_refs,
    } = input;
    let edge = dependency_edge(DependencyEdgeInput {
        source_ref: &artifact.artifact_ref,
        target_ref,
        target_kind,
        relation,
        required,
        scope: &artifact.kind,
        evidence_refs,
    })?;
    push_bounded(edges, edge, MAX_ARTIFACT_RECORDS, "artifact dependency edges")
}

pub(in super::super) fn dependency_edge(input: DependencyEdgeInput<'_>) -> Result<ArtifactDependencyEdge> {
    let value = dependency_edge_value(input)?;
    let edge_ref = canonical_hash(&value)?;
    Ok(ArtifactDependencyEdge {
        edge_ref,
        source_ref: input.source_ref.to_string(),
        target_ref: input.target_ref.to_string(),
        target_kind: input.target_kind.to_string(),
        relation: input.relation.to_string(),
        required: input.required,
        scope: input.scope.to_string(),
        evidence_refs: input.evidence_refs.to_vec(),
        value,
    })
}

#[derive(Clone, Copy)]
pub(in super::super) struct DependencyEdgeInput<'a> {
    pub(in super::super) source_ref: &'a str,
    pub(in super::super) target_ref: &'a str,
    pub(in super::super) target_kind: &'a str,
    pub(in super::super) relation: &'a str,
    pub(in super::super) required: bool,
    pub(in super::super) scope: &'a str,
    pub(in super::super) evidence_refs: &'a [String],
}
