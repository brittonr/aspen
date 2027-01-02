use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(crate) fn validate_manifest_identity(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    if input.schema != super::SYSTEM_EXTENSION_MANIFEST_SCHEMA {
        issues.push_item(super::ManifestIssue::SchemaMismatch {
            actual: input.schema.clone(),
            expected: super::SYSTEM_EXTENSION_MANIFEST_SCHEMA.to_string(),
        });
    }
    validate_identity_identifiers(input, issues);
    if input.initial_generation != super::INITIAL_SYSTEM_EXTENSION_GENERATION {
        issues.push_item(super::ManifestIssue::InitialGenerationMismatch {
            actual: input.initial_generation,
            expected: super::INITIAL_SYSTEM_EXTENSION_GENERATION,
        });
    }
}

fn validate_identity_identifiers(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    for (field, value) in [("extension-id", &input.extension_id), ("service-id", &input.service_id)] {
        if !super::valid_token(value) {
            issues.push_item(super::ManifestIssue::MalformedIdentifier {
                field,
                value: value.clone(),
            });
        }
    }
    if !super::valid_ref(&input.implementation_ref) {
        issues.push_item(super::ManifestIssue::MalformedRef {
            field: "implementation-ref",
            value: input.implementation_ref.clone(),
        });
    }
}

pub(crate) fn validate_callbacks(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) -> Vec<super::CallbackKind> {
    validate_count("callback-groups", input.callback_groups.len(), issues);
    if super::duplicates(&input.callback_groups) {
        issues.push_item(super::ManifestIssue::DuplicateItem("callback-groups"));
    }
    let mut callbacks = Vec::with_capacity(input.callback_groups.len());
    for callback in &input.callback_groups {
        match super::CallbackKind::parse(callback) {
            Some(callback) => callbacks.push(callback),
            None => issues.push_item(super::ManifestIssue::UnknownCallback(callback.clone())),
        }
    }
    for required in super::REQUIRED_LIFECYCLE_CALLBACKS {
        if !callbacks.contains(&required) {
            issues.push_item(super::ManifestIssue::MissingLifecycleCallback(required));
        }
    }
    callbacks
}

pub(crate) fn validate_tier(
    admission: &crate::fabric::ExtensionTierAdmission,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    if admission.tier != crate::fabric::ExtensionTier::SystemExtension {
        issues.push_item(super::ManifestIssue::WrongExtensionTier(admission.tier));
    }
    let is_complete = crate::fabric::REQUIRED_SYSTEM_EXTENSION_EVIDENCE
        .iter()
        .all(|required| admission.supporting_evidence.contains(required));
    if !is_complete {
        issues.push_item(super::ManifestIssue::IncompleteTierAdmission);
    }
}

pub(crate) fn validate_profile(
    input: &super::SystemExtensionManifestInput,
    admitted_profiles: &[super::ExecutionProfile],
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    if !admitted_profiles.contains(&input.execution_profile) {
        issues.push_item(super::ManifestIssue::ExecutionProfileNotAdmitted(input.execution_profile));
    }
}

pub(crate) fn validate_refs(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    validate_ref_set("capability-refs", &input.capability_refs, true, issues);
    validate_ref_set("policy-refs", &input.policy_refs, true, issues);
    validate_ref_set("provenance-refs", &input.provenance_refs, true, issues);
    if !super::valid_ref(&input.evidence_profile_ref) {
        issues.push_item(super::ManifestIssue::MalformedRef {
            field: "evidence-profile-ref",
            value: input.evidence_profile_ref.clone(),
        });
    }
}

pub(crate) fn validate_state(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    if !super::valid_token(&input.state_schema) {
        issues.push_item(super::ManifestIssue::MalformedIdentifier {
            field: "state-schema",
            value: input.state_schema.clone(),
        });
    }
    validate_compatible_state_schemas(input, issues);
    if !input.compatible_state_schemas.contains(&input.state_schema) {
        issues.push_item(super::ManifestIssue::StateSchemaNotSelfCompatible(input.state_schema.clone()));
    }
}

fn validate_compatible_state_schemas(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    validate_count("compatible-state-schemas", input.compatible_state_schemas.len(), issues);
    if super::duplicates(&input.compatible_state_schemas) {
        issues.push_item(super::ManifestIssue::DuplicateItem("compatible-state-schemas"));
    }
    for schema in &input.compatible_state_schemas {
        if !super::valid_token(schema) {
            issues.push_item(super::ManifestIssue::MalformedIdentifier {
                field: "compatible-state-schema",
                value: schema.clone(),
            });
        }
    }
}

pub(crate) fn validate_non_claims(
    input: &super::SystemExtensionManifestInput,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    validate_count("non-claims", input.non_claims.len(), issues);
    if super::duplicates(&input.non_claims) {
        issues.push_item(super::ManifestIssue::DuplicateItem("non-claims"));
    }
    for required in super::REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS {
        if !input.non_claims.contains(&required) {
            issues.push_item(super::ManifestIssue::MissingNonClaim(required));
        }
    }
}

pub(crate) fn validate_ports(
    input: &super::SystemExtensionManifestInput,
    context: super::SystemExtensionAdmissionContext<'_>,
    issues: &mut impl VecSink<super::ManifestIssue>,
) -> (Vec<crate::fabric::FabricPortBinding>, Vec<crate::fabric::FabricPortBinding>) {
    if input.required_ports.is_empty() {
        issues.push_item(super::ManifestIssue::MissingRequiredPort);
    }
    validate_count("required-ports", input.required_ports.len(), issues);
    validate_count("optional-ports", input.optional_ports.len(), issues);
    validate_port_keys(input, issues);

    let mut required = Vec::with_capacity(input.required_ports.len());
    for requirement in &input.required_ports {
        validate_port_authority(requirement, context.tier_admission, issues);
        match crate::fabric::resolve_fabric_port_binding(context.registry, requirement) {
            Ok(binding) => required.push(binding),
            Err(port_issues) => issues.push_item(super::ManifestIssue::RequiredPortDenied {
                key: super::intake::requirement_key(requirement),
                issues: port_issues,
            }),
        }
    }

    let mut optional = Vec::with_capacity(input.optional_ports.len());
    for requirement in &input.optional_ports {
        validate_port_authority(requirement, context.tier_admission, issues);
        let is_available =
            context.registry.descriptors().iter().any(|descriptor| descriptor.port_id == requirement.port_id);
        if !is_available {
            continue;
        }
        match crate::fabric::resolve_fabric_port_binding(context.registry, requirement) {
            Ok(binding) => optional.push(binding),
            Err(port_issues) => issues.push_item(super::ManifestIssue::OptionalPortDenied {
                key: super::intake::requirement_key(requirement),
                issues: port_issues,
            }),
        }
    }
    required.sort_by(|left, right| left.key.cmp(&right.key));
    optional.sort_by(|left, right| left.key.cmp(&right.key));
    debug_assert!(required.len() <= input.required_ports.len());
    debug_assert!(optional.len() <= input.optional_ports.len());
    (required, optional)
}

fn validate_port_keys(input: &super::SystemExtensionManifestInput, issues: &mut impl VecSink<super::ManifestIssue>) {
    let mut keys = alloc::collections::BTreeSet::new();
    for requirement in input.required_ports.iter().chain(input.optional_ports.iter()) {
        let key = super::intake::requirement_key(requirement);
        if !keys.insert(key.clone()) {
            issues.push_item(super::ManifestIssue::DuplicatePortKey(key));
        }
    }
}

fn validate_port_authority(
    requirement: &crate::fabric::FabricPortRequirement,
    admission: &crate::fabric::ExtensionTierAdmission,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    for authority in &requirement.allowed_authorities {
        if !admission.admitted_authorities.contains(authority) {
            issues.push_item(super::ManifestIssue::PortAuthorityNotAdmitted {
                key: super::intake::requirement_key(requirement),
                authority: *authority,
            });
        }
    }
}

fn validate_ref_set(
    field: &'static str,
    refs: &[String],
    require_nonempty: bool,
    issues: &mut impl VecSink<super::ManifestIssue>,
) {
    if require_nonempty && refs.is_empty() {
        issues.push_item(super::ManifestIssue::EmptyRefSet(field));
    }
    validate_count(field, refs.len(), issues);
    if super::duplicates(refs) {
        issues.push_item(super::ManifestIssue::DuplicateItem(field));
    }
    for reference in refs {
        if !super::valid_ref(reference) {
            issues.push_item(super::ManifestIssue::MalformedRef {
                field,
                value: reference.clone(),
            });
        }
    }
}

fn validate_count(field: &'static str, actual: usize, issues: &mut impl VecSink<super::ManifestIssue>) {
    if actual > super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push_item(super::ManifestIssue::TooManyItems {
            field,
            actual,
            maximum: super::MAX_SYSTEM_EXTENSION_ITEMS,
        });
    }
}
