//! Canonical Preserves encodings of resource identities, records, metadata, and conditions.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const IDENTITY_LABEL: &str = "resource-identity-v1";

impl ResourceIdentity {
    /// The canonical resource ref: BLAKE3 over the identity record's canonical bytes.
    pub fn canonical_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    /// Preserves encoding of the identity.
    pub fn to_value(&self) -> PackedValue {
        record(IDENTITY_LABEL, vec![
            string(&self.resource_type),
            string(&self.scope_ref),
            string(&self.scoped_name),
        ])
    }
}

pub fn resource_record_to_value(resource: &ResourceRecord) -> PackedValue {
    record("resource-record-v1", vec![
        string(&resource.resource_type),
        string(&resource.resource_ref),
        string(&resource.scope_ref),
        string(&resource.name),
        u64_value(resource.generation),
        string(&resource.desired_ref),
        optional_ref_value(resource.observed_ref.as_deref()),
        resource_metadata_to_value(&resource.metadata),
        refs_sequence(&resource.evidence_refs),
    ])
}

pub fn resource_metadata_to_value(metadata: &ResourceMetadata) -> PackedValue {
    let labels: Vec<PackedValue> = metadata
        .labels
        .iter()
        .map(|(key, value)| record("label", vec![string(key), string(value)]))
        .collect();
    let annotations: Vec<PackedValue> = metadata
        .annotations
        .iter()
        .map(|(key, value)| record("annotation", vec![string(key), string(value)]))
        .collect();
    let owner_refs = metadata.owner_refs.iter().map(owner_ref_value).collect();
    debug_assert_eq!(labels.len(), metadata.labels.len());
    debug_assert_eq!(annotations.len(), metadata.annotations.len());
    record("resource-metadata-v1", vec![
        record("labels", vec![sequence(labels)]),
        record("annotations", vec![sequence(annotations)]),
        record("owner-refs", vec![sequence(owner_refs)]),
        record("finalizers", vec![refs_sequence(&metadata.finalizers)]),
        refs_sequence(&metadata.evidence_refs),
    ])
}

fn owner_ref_value(owner: &OwnerRef) -> PackedValue {
    record("owner-ref", vec![
        string(&owner.resource_ref),
        string(&owner.resource_type),
        bool_value(BooleanAtom::from(owner.block_delete_on_deletion)),
    ])
}

pub fn status_condition_to_value(condition: &StatusCondition) -> PackedValue {
    record("resource-condition-v1", vec![
        u64_value(condition.observed_generation),
        string(&condition.condition_type),
        symbol(condition.status.as_str()),
        string(&condition.reason),
        symbol(condition.severity.as_str()),
        string(&condition.message),
        refs_sequence(&condition.evidence_refs),
        optional_ref_value(condition.observed_state_ref.as_deref()),
    ])
}
