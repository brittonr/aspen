use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Issues a profile can raise besides missing non-claims: the schema, the id, the ref, eight
/// limits, and a duplicate and a size issue for each of its two unique lists.
const PROFILE_FIELD_ISSUES: usize = 15;

pub fn validate_durable_profile(profile: &DurableStateProfile) -> Result<(), Vec<DurabilityIssue>> {
    let mut issues = Vec::with_capacity(PROFILE_FIELD_ISSUES + REQUIRED_DURABILITY_NON_CLAIM_COUNT);
    if profile.schema != DURABLE_STATE_PROFILE_SCHEMA {
        issues.push(DurabilityIssue::ProfileSchemaMismatch);
    }
    validate_token(crate::shared::FieldTag("profile-id"), &profile.profile_id, &mut issues);
    if !crate::fabric::valid_blake3_ref(&profile.profile_ref) {
        issues.push(DurabilityIssue::MalformedContentRef("profile-ref"));
    }
    validate_positive_limit("max-namespaces", profile.max_namespaces, &mut issues);
    validate_positive_limit("max-log-records", profile.max_log_records, &mut issues);
    validate_positive_limit("max-ordered-entries", profile.max_ordered_entries, &mut issues);
    validate_positive_limit("max-operation-bytes", profile.max_operation_bytes, &mut issues);
    validate_positive_limit("max-namespace-bytes", profile.max_namespace_bytes, &mut issues);
    validate_positive_limit("max-batch-operations", profile.max_batch_operations, &mut issues);
    validate_positive_limit("max-snapshots", profile.max_snapshots, &mut issues);
    validate_positive_limit("max-effect-transactions", profile.max_effect_transactions, &mut issues);
    validate_unique("supported-levels", &profile.supported_levels, &mut issues);
    validate_unique("non-claims", &profile.non_claims, &mut issues);
    for required in REQUIRED_DURABILITY_NON_CLAIMS {
        if !profile.non_claims.contains(&required) {
            issues.push(DurabilityIssue::MissingNonClaim(required));
        }
    }
    debug_assert!(!issues.is_empty() || profile.schema == DURABLE_STATE_PROFILE_SCHEMA);
    debug_assert!(!issues.is_empty() || profile.non_claims.len() >= REQUIRED_DURABILITY_NON_CLAIM_COUNT);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

pub fn validate_namespace_descriptor(
    profile: &DurableStateProfile,
    descriptor: &DurableNamespaceDescriptor,
) -> Result<(), Vec<DurabilityIssue>> {
    let mut issues = validate_durable_profile(profile).err().unwrap_or_default();
    if descriptor.schema != DURABLE_STATE_NAMESPACE_SCHEMA {
        issues.push(DurabilityIssue::NamespaceSchemaMismatch);
    }
    if descriptor.profile_ref != profile.profile_ref {
        issues.push(DurabilityIssue::MalformedContentRef("namespace-profile-ref"));
    }
    validate_token(crate::shared::FieldTag("adapter-id"), &descriptor.adapter_id, &mut issues);
    validate_token(crate::shared::FieldTag("namespace-id"), &descriptor.namespace_id, &mut issues);
    if descriptor.generation == 0 {
        issues.push(DurabilityIssue::ZeroLimit("generation"));
    }
    if !crate::fabric::valid_blake3_ref(&descriptor.value_schema_ref) {
        issues.push(DurabilityIssue::MalformedContentRef("value-schema-ref"));
    }
    if let Some(authority_ref) = &descriptor.retention_authority_ref
        && !crate::fabric::valid_blake3_ref(authority_ref)
    {
        issues.push(DurabilityIssue::MalformedContentRef("retention-authority-ref"));
    }
    validate_positive_limit("quota-bytes", descriptor.quota_bytes, &mut issues);
    validate_atomicity_domain(profile, descriptor, &mut issues);
    debug_assert!(!issues.is_empty() || descriptor.schema == DURABLE_STATE_NAMESPACE_SCHEMA);
    debug_assert!(!issues.is_empty() || descriptor.generation > 0);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

fn validate_atomicity_domain(
    profile: &DurableStateProfile,
    descriptor: &DurableNamespaceDescriptor,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    validate_atomicity_identity(descriptor, issues);
    validate_atomicity_limits(profile, &descriptor.atomicity_domain, issues);
}

fn validate_atomicity_identity(descriptor: &DurableNamespaceDescriptor, issues: &mut impl VecSink<DurabilityIssue>) {
    let domain = &descriptor.atomicity_domain;
    validate_token(crate::shared::FieldTag("atomicity-domain-id"), &domain.domain_id, issues);
    if domain.adapter_id != descriptor.adapter_id {
        issues.push_item(DurabilityIssue::AdapterMismatch);
    }
    if domain.namespace_id != descriptor.namespace_id {
        issues.push_item(DurabilityIssue::NamespaceMismatch);
    }
    if domain.generation != descriptor.generation {
        issues.push_item(DurabilityIssue::GenerationMismatch {
            expected: descriptor.generation,
            actual: domain.generation,
        });
    }
    if domain.object_classes.is_empty() {
        issues.push_item(DurabilityIssue::EmptyField("atomicity-object-classes"));
    }
}

fn validate_atomicity_limits(
    profile: &DurableStateProfile,
    domain: &AtomicityDomain,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    validate_unique("atomicity-object-classes", &domain.object_classes, issues);
    validate_unique("atomicity-supported-levels", &domain.supported_levels, issues);
    validate_positive_limit("atomicity-max-operations", domain.max_operations, issues);
    validate_positive_limit("atomicity-max-bytes", domain.max_bytes, issues);
    validate_atomicity_bounds(profile, domain, issues);
}

fn validate_atomicity_bounds(
    profile: &DurableStateProfile,
    domain: &AtomicityDomain,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if domain.max_operations > profile.max_batch_operations {
        issues.push_item(DurabilityIssue::OperationLimitExceeded {
            actual: domain.max_operations,
            maximum: profile.max_batch_operations,
        });
    }
    if domain.max_bytes > profile.max_namespace_bytes {
        issues.push_item(DurabilityIssue::ByteLimitExceeded {
            actual: domain.max_bytes,
            maximum: profile.max_namespace_bytes,
        });
    }
    for level in &domain.supported_levels {
        if !profile.supported_levels.contains(level) {
            issues.push_item(DurabilityIssue::UnsupportedDurability(*level));
        }
    }
}

fn validate_token(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<DurabilityIssue>) {
    if value.is_empty() {
        issues.push_item(DurabilityIssue::EmptyField(field.0));
    } else if value.len() > MAX_DURABILITY_TEXT_BYTES || !crate::fabric::valid_fabric_token(value) {
        issues.push_item(DurabilityIssue::MalformedField(field.0));
    }
}

fn validate_positive_limit(field: &'static str, value: u64, issues: &mut impl VecSink<DurabilityIssue>) {
    if value == 0 {
        issues.push_item(DurabilityIssue::ZeroLimit(field));
    }
}

fn validate_unique<T: Ord>(field: &'static str, values: &[T], issues: &mut impl VecSink<DurabilityIssue>) {
    let mut sorted = values.iter().collect::<Vec<_>>();
    sorted.sort();
    if sorted.windows(ADJACENT_PAIR_WIDTH).any(|pair| pair[0] == pair[1]) {
        issues.push_item(DurabilityIssue::DuplicateValue(field));
    }
    if values.len() > MAX_DURABILITY_COLLECTION_ITEMS {
        issues.push_item(DurabilityIssue::CollectionLimitExceeded);
    }
}
