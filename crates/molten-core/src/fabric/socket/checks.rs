use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_boundary.port_registry]
pub fn build_fabric_port_registry(
    descriptors: &[FabricPortDescriptor],
) -> Result<FabricPortRegistry, Vec<FabricPortIssue>> {
    let mut issues = Vec::with_capacity(descriptors.len().min(crate::fabric::MAX_FABRIC_PORTS));
    if descriptors.is_empty() {
        issues.push(FabricPortIssue::EmptyRegistry);
    }
    if descriptors.len() > crate::fabric::MAX_FABRIC_PORTS {
        issues.push(FabricPortIssue::TooManyPorts {
            actual: descriptors.len(),
            maximum: crate::fabric::MAX_FABRIC_PORTS,
        });
    }

    let mut keys = alloc::collections::BTreeSet::new();
    for descriptor in descriptors {
        validate_descriptor(descriptor, &mut issues);
        let key = descriptor.key();
        if !keys.insert(key.clone()) {
            issues.push(FabricPortIssue::DuplicatePort(key));
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut normalized = descriptors.iter().cloned().map(normalize_descriptor).collect::<Vec<_>>();
    normalized.sort_by_key(FabricPortDescriptor::key);
    debug_assert_eq!(normalized.len(), descriptors.len());
    debug_assert!(!normalized.is_empty());
    Ok(FabricPortRegistry {
        descriptors: normalized,
    })
}

// r[impl molten.fabric_boundary.port_registry]
pub fn resolve_fabric_port_binding(
    registry: &FabricPortRegistry,
    requirement: &FabricPortRequirement,
) -> Result<FabricPortBinding, Vec<FabricPortIssue>> {
    let mut issues = Vec::new();
    validate_requirement(requirement, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }

    let matching_id = registry
        .descriptors
        .iter()
        .filter(|descriptor| descriptor.port_id == requirement.port_id)
        .collect::<Vec<_>>();
    if matching_id.is_empty() {
        return Err(vec![FabricPortIssue::UnknownPort(requirement.port_id.clone())]);
    }

    let Some(descriptor) = matching_id.iter().copied().find(|descriptor| descriptor.version == requirement.version)
    else {
        let mut available = matching_id.iter().map(|descriptor| descriptor.version.clone()).collect::<Vec<_>>();
        available.sort();
        available.dedup();
        return Err(vec![FabricPortIssue::UnsupportedVersion {
            port_id: requirement.port_id.clone(),
            requested: requirement.version.clone(),
            available,
        }]);
    };

    validate_binding_compatibility(descriptor, requirement, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }

    debug_assert_eq!(descriptor.port_id, requirement.port_id);
    debug_assert_eq!(descriptor.version, requirement.version);
    Ok(FabricPortBinding {
        key: descriptor.key(),
        class: descriptor.class,
        implementation_profile: descriptor.implementation_profile.clone(),
        conformance_refs: descriptor.conformance_refs.clone(),
        non_claims: descriptor.non_claims.clone(),
    })
}

fn validate_descriptor(descriptor: &FabricPortDescriptor, issues: &mut impl VecSink<FabricPortIssue>) {
    if descriptor.schema != FABRIC_PORT_DESCRIPTOR_SCHEMA {
        issues.push_item(FabricPortIssue::DescriptorSchemaMismatch {
            actual: descriptor.schema.clone(),
            expected: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        });
    }
    validate_token_field(crate::shared::FieldTag("port-id"), &descriptor.port_id, issues);
    validate_token_field(crate::shared::FieldTag("version"), &descriptor.version, issues);
    validate_token_field(crate::shared::FieldTag("implementation-profile"), &descriptor.implementation_profile, issues);
    validate_token_list("operation-classes", &descriptor.operation_classes, true, issues);
    validate_token_list("input-schema-refs", &descriptor.input_schema_refs, true, issues);
    validate_token_list("output-schema-refs", &descriptor.output_schema_refs, true, issues);
    validate_enum_list("authority-requirements", &descriptor.authority_requirements, issues);
    validate_enum_list("resource-requirements", &descriptor.resource_requirements, issues);
    validate_conformance_refs(&descriptor.conformance_refs, issues);
    validate_descriptor_non_claims(&descriptor.non_claims, issues);
}

fn validate_requirement(requirement: &FabricPortRequirement, issues: &mut impl VecSink<FabricPortIssue>) {
    validate_token_field(crate::shared::FieldTag("required-port-id"), &requirement.port_id, issues);
    validate_token_field(crate::shared::FieldTag("required-version"), &requirement.version, issues);
    validate_token_field(crate::shared::FieldTag("expected-profile"), &requirement.expected_profile, issues);
    validate_token_list("required-operation-classes", &requirement.operation_classes, true, issues);
    validate_token_list("required-input-schema-refs", &requirement.input_schema_refs, true, issues);
    validate_token_list("required-output-schema-refs", &requirement.output_schema_refs, true, issues);
    validate_enum_list("allowed-authorities", &requirement.allowed_authorities, issues);
    validate_enum_list("available-resources", &requirement.available_resources, issues);
}

fn validate_binding_compatibility(
    descriptor: &FabricPortDescriptor,
    requirement: &FabricPortRequirement,
    issues: &mut impl VecSink<FabricPortIssue>,
) {
    if !descriptor.enabled {
        issues.push_item(FabricPortIssue::DisabledPort(descriptor.key()));
    }
    if descriptor.class != requirement.class {
        issues.push_item(FabricPortIssue::ClassMismatch {
            expected: requirement.class,
            actual: descriptor.class,
        });
    }
    for operation in &requirement.operation_classes {
        if !descriptor.operation_classes.contains(operation) {
            issues.push_item(FabricPortIssue::MissingOperation(operation.clone()));
        }
    }
    if sorted_strings(&descriptor.input_schema_refs) != sorted_strings(&requirement.input_schema_refs) {
        issues.push_item(FabricPortIssue::SchemaSetMismatch("input-schema-refs"));
    }
    if sorted_strings(&descriptor.output_schema_refs) != sorted_strings(&requirement.output_schema_refs) {
        issues.push_item(FabricPortIssue::SchemaSetMismatch("output-schema-refs"));
    }
    for authority in &descriptor.authority_requirements {
        if !requirement.allowed_authorities.contains(authority) {
            issues.push_item(FabricPortIssue::OverAuthorizingPort(*authority));
        }
    }
    for resource in &descriptor.resource_requirements {
        if !requirement.available_resources.contains(resource) {
            issues.push_item(FabricPortIssue::ResourceUnavailable(*resource));
        }
    }
    if descriptor.determinism != requirement.expected_determinism {
        issues.push_item(FabricPortIssue::DeterminismMismatch {
            expected: requirement.expected_determinism,
            actual: descriptor.determinism,
        });
    }
    if descriptor.replay != requirement.expected_replay {
        issues.push_item(FabricPortIssue::ReplayMismatch {
            expected: requirement.expected_replay,
            actual: descriptor.replay,
        });
    }
    if descriptor.implementation_profile != requirement.expected_profile {
        issues.push_item(FabricPortIssue::SilentProfileSubstitution {
            expected: requirement.expected_profile.clone(),
            actual: descriptor.implementation_profile.clone(),
        });
    }
    debug_assert_eq!(descriptor.port_id, requirement.port_id);
    debug_assert_eq!(descriptor.version, requirement.version);
}

fn validate_token_field(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<FabricPortIssue>) {
    if value.is_empty() {
        issues.push_item(FabricPortIssue::EmptyField(field.0));
        return;
    }
    if !crate::fabric::valid_fabric_token(value) {
        issues.push_item(FabricPortIssue::MalformedField {
            field: field.0,
            value: value.to_string(),
        });
    }
}

fn validate_token_list(
    field: &'static str,
    values: &[String],
    nonempty: bool,
    issues: &mut impl VecSink<FabricPortIssue>,
) {
    if nonempty && values.is_empty() {
        issues.push_item(FabricPortIssue::EmptyField(field));
    }
    if values.len() > crate::fabric::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(FabricPortIssue::TooManyFieldValues {
            field,
            actual: values.len(),
            maximum: crate::fabric::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    if crate::fabric::has_duplicates(values) {
        issues.push_item(FabricPortIssue::DuplicateFieldValue(field));
    }
    for value in values {
        if !crate::fabric::valid_fabric_token(value) {
            issues.push_item(FabricPortIssue::MalformedField {
                field,
                value: value.clone(),
            });
        }
    }
    debug_assert!(!field.is_empty());
    debug_assert!(crate::fabric::MAX_FABRIC_COLLECTION_ITEMS > 0);
}

fn validate_enum_list<T: Ord>(field: &'static str, values: &[T], issues: &mut impl VecSink<FabricPortIssue>) {
    if values.len() > crate::fabric::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(FabricPortIssue::TooManyFieldValues {
            field,
            actual: values.len(),
            maximum: crate::fabric::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    if crate::fabric::has_duplicates(values) {
        issues.push_item(FabricPortIssue::DuplicateFieldValue(field));
    }
}

fn validate_conformance_refs(refs: &[String], issues: &mut impl VecSink<FabricPortIssue>) {
    if refs.is_empty() {
        issues.push_item(FabricPortIssue::EmptyField("conformance-refs"));
    }
    validate_enum_list("conformance-refs", refs, issues);
    for reference in refs {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push_item(FabricPortIssue::MalformedConformanceRef(reference.clone()));
        }
    }
}

fn validate_descriptor_non_claims(
    non_claims: &[crate::fabric::FabricNonClaim],
    issues: &mut impl VecSink<FabricPortIssue>,
) {
    validate_enum_list("non-claims", non_claims, issues);
    crate::fabric::validate_required_non_claims(non_claims, |missing| {
        issues.push_item(FabricPortIssue::MissingNonClaim(missing));
    });
}

fn normalize_descriptor(mut descriptor: FabricPortDescriptor) -> FabricPortDescriptor {
    descriptor.operation_classes.sort();
    descriptor.input_schema_refs.sort();
    descriptor.output_schema_refs.sort();
    descriptor.authority_requirements.sort();
    descriptor.resource_requirements.sort();
    descriptor.conformance_refs.sort();
    descriptor.non_claims.sort();
    descriptor
}

fn sorted_strings(values: &[String]) -> Vec<String> {
    let mut sorted = values.to_vec();
    sorted.sort();
    sorted
}
