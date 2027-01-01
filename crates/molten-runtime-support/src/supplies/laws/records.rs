use molten_resources_core::records::*;

type Failure = molten_node_host::error::Failure;
type Result<T, E = Failure> = std::result::Result<T, E>;

/// Validate the identity and metadata of a canonical resource record.
pub fn validate_resource_record(resource: &ResourceRecord) -> Result<ResourceRecord> {
    molten_resources_core::records::validate_resource_record(resource).map_err(Failure::from_kernel)
}

/// Validate resource metadata bounds and label/annotation shapes.
pub fn validate_metadata(metadata: &ResourceMetadata) -> Result<()> {
    molten_resources_core::records::validate_metadata(metadata).map_err(Failure::from_kernel)
}

/// Validate resource identity fields (`ResourceIdentity::validate` in the `Failure` form).
pub fn validate_resource_identity(identity: &ResourceIdentity) -> Result<()> {
    identity.validate().map_err(Failure::from_kernel)
}

/// Validate a scoped resource name: non-empty, bounded, lowercase ASCII, digits, `-` and `.`.
pub fn validate_scoped_name(name: &str) -> Result<()> {
    molten_resources_core::records::validate_scoped_name(name).map_err(Failure::from_kernel)
}

/// Validate a status condition against the current resource generation.
pub fn validate_status_condition(condition: &StatusCondition, current_generation: u64) -> Result<()> {
    molten_resources_core::records::validate_status_condition(condition, current_generation)
        .map_err(Failure::from_kernel)
}

/// Evaluate deletion eligibility from owner refs, finalizers, pins, retention, and authority.
pub fn evaluate_deletion_gate(input: &DeletionGateInput) -> Result<DeletionDecision> {
    molten_resources_core::records::evaluate_deletion_gate(input).map_err(Failure::from_kernel)
}
