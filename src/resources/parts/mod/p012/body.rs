
// ---------------------------------------------------------------------------
// Preserves encoding helpers
// ---------------------------------------------------------------------------

pub fn resource_record_to_value(resource: &ResourceRecord) -> IoValue {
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

pub fn resource_metadata_to_value(metadata: &ResourceMetadata) -> IoValue {
    let labels: Vec<IoValue> = metadata
        .labels
        .iter()
        .map(|(key, value)| record("label", vec![string(key), string(value)]))
        .collect();
    let annotations: Vec<IoValue> = metadata
        .annotations
        .iter()
        .map(|(key, value)| record("annotation", vec![string(key), string(value)]))
        .collect();
    let owner_refs: Vec<IoValue> = metadata
        .owner_refs
        .iter()
        .map(|owner| {
            record("owner-ref", vec![
                string(&owner.resource_ref),
                string(&owner.resource_type),
                bool_value(owner.block_delete_on_deletion),
            ])
        })
        .collect();
    let finalizers: Vec<IoValue> = metadata.finalizers.iter().map(string).collect();

    record("resource-metadata-v1", vec![
        record("labels", vec![sequence(labels)]),
        record("annotations", vec![sequence(annotations)]),
        record("owner-refs", vec![sequence(owner_refs)]),
        record("finalizers", vec![sequence(finalizers)]),
        refs_sequence(&metadata.evidence_refs),
    ])
}

pub fn status_condition_to_value(condition: &StatusCondition) -> IoValue {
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
