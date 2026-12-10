use super::*;

pub(super) fn boundary_value(report: &FabricBoundaryReport) -> preserves::IOValue {
    crate::codec::record("fabric-boundary-v1", vec![
        crate::codec::string(FABRIC_BOUNDARY_SCHEMA),
        field("identity", crate::codec::string(report.identity.as_str())),
        field("mechanisms", strings_value(report.mechanisms.iter().map(|mechanism| mechanism.as_str()))),
        field("core-owned-workload-semantics", strings_value(std::iter::empty::<&str>())),
        field("non-claims", strings_value(report.non_claims.iter().map(|non_claim| non_claim.as_str()))),
        checks_value(&[
            "workload-neutral-fabric",
            "mechanisms-only-in-core",
            "extension-semantics-excluded",
            "non-claims-explicit",
        ]),
    ])
}

pub(super) fn extension_tier_admission_value(admission: &ExtensionTierAdmission) -> preserves::IOValue {
    crate::codec::record("fabric-tier-admission-v1", vec![
        crate::codec::string(FABRIC_TIER_ADMISSION_SCHEMA),
        field("tier", crate::codec::string(admission.tier.as_str())),
        field(
            "authorities",
            strings_value(admission.admitted_authorities.iter().map(|authority| authority.as_str())),
        ),
        field(
            "supporting-evidence",
            strings_value(admission.supporting_evidence.iter().map(|evidence| evidence.as_str())),
        ),
        checks_value(&[
            "tier-explicit",
            "authority-declared",
            "artifact-possession-not-authority",
        ]),
    ])
}

pub(super) fn port_descriptor_value(descriptor: &FabricPortDescriptor) -> preserves::IOValue {
    crate::codec::record("fabric-port-descriptor-v1", vec![
        crate::codec::string(FABRIC_PORT_DESCRIPTOR_SCHEMA),
        field("port-id", crate::codec::string(&descriptor.port_id)),
        field("version", crate::codec::string(&descriptor.version)),
        field("class", crate::codec::string(descriptor.class.as_str())),
        field("operations", strings_value(descriptor.operation_classes.iter().map(String::as_str))),
        field("input-schemas", strings_value(descriptor.input_schema_refs.iter().map(String::as_str))),
        field("output-schemas", strings_value(descriptor.output_schema_refs.iter().map(String::as_str))),
        field(
            "authorities",
            strings_value(descriptor.authority_requirements.iter().map(|authority| authority.as_str())),
        ),
        field(
            "resources",
            strings_value(descriptor.resource_requirements.iter().map(|resource| resource.as_str())),
        ),
        field("determinism", crate::codec::string(descriptor.determinism.as_str())),
        field("replay", crate::codec::string(descriptor.replay.as_str())),
        field("implementation-profile", crate::codec::string(&descriptor.implementation_profile)),
        field("conformance-refs", strings_value(descriptor.conformance_refs.iter().map(String::as_str))),
        field("non-claims", strings_value(descriptor.non_claims.iter().map(|non_claim| non_claim.as_str()))),
        field("enabled", crate::codec::bool_value(descriptor.enabled)),
        checks_value(&[
            "canonical-port-key",
            "profile-explicit",
            "authority-is-requirement-not-grant",
            "adapter-types-excluded",
        ]),
    ])
}

pub(super) fn port_registry_value(registry: &FabricPortRegistry) -> crate::failures::Result<preserves::IOValue> {
    let mut descriptor_refs = Vec::with_capacity(registry.descriptors().len());
    for descriptor in registry.descriptors() {
        let descriptor_value = port_descriptor_value(descriptor);
        descriptor_refs.push(crate::codec::canonical_hash(&descriptor_value)?);
    }
    Ok(crate::codec::record("fabric-port-registry-v1", vec![
        crate::codec::string(FABRIC_PORT_REGISTRY_SCHEMA),
        field("descriptor-refs", strings_value(descriptor_refs.iter().map(String::as_str))),
        checks_value(&["keys-unique", "versions-exact", "silent-substitution-denied"]),
    ]))
}

pub(super) fn fabric_port_binding_value(
    binding: &FabricPortBinding,
    descriptor_ref: &str,
    registry_ref: &str,
) -> preserves::IOValue {
    crate::codec::record("fabric-port-binding-v1", vec![
        crate::codec::string(FABRIC_PORT_BINDING_SCHEMA),
        field("port-id", crate::codec::string(&binding.key.port_id)),
        field("version", crate::codec::string(&binding.key.version)),
        field("class", crate::codec::string(binding.class.as_str())),
        field("implementation-profile", crate::codec::string(&binding.implementation_profile)),
        field("descriptor-ref", crate::codec::string(descriptor_ref)),
        field("registry-ref", crate::codec::string(registry_ref)),
        field("conformance-refs", strings_value(binding.conformance_refs.iter().map(String::as_str))),
        field("non-claims", strings_value(binding.non_claims.iter().map(|non_claim| non_claim.as_str()))),
        checks_value(&[
            "exact-port-version",
            "exact-profile",
            "schemas-compatible",
            "binding-is-not-behavioral-proof",
        ]),
    ])
}

pub(super) fn evidence_profile_value(summary: &FabricEvidenceProfileSummary) -> preserves::IOValue {
    let rules = summary
        .rules
        .iter()
        .map(|rule| {
            crate::codec::record("evidence-rule", vec![
                crate::codec::string(rule.boundary.as_str()),
                crate::codec::string(rule.emission.as_str()),
            ])
        })
        .collect::<Vec<_>>();
    crate::codec::record("fabric-evidence-profile-v1", vec![
        crate::codec::string(FABRIC_EVIDENCE_PROFILE_SCHEMA),
        field("profile-id", crate::codec::string(&summary.profile_id)),
        field("class", crate::codec::string(summary.class.as_str())),
        field("rules", crate::codec::sequence(rules)),
        field("aggregate-limit-ref", optional_string_value(summary.aggregate_limit_ref.as_deref())),
        field("non-claims", strings_value(summary.non_claims.iter().map(|non_claim| non_claim.as_str()))),
        checks_value(&[
            "semantic-boundaries-canonical",
            "internal-operations-bounded",
            "debug-profile-not-production-default",
        ]),
    ])
}

pub(super) fn reference_matrix_suite_value(summary: &ReferenceMatrixSummary) -> preserves::IOValue {
    let matrices = summary.matrices.iter().map(reference_matrix_value).collect::<Vec<_>>();
    crate::codec::record("fabric-reference-matrix-suite-v1", vec![
        crate::codec::string(FABRIC_REFERENCE_MATRIX_SUITE_SCHEMA),
        field("matrices", crate::codec::sequence(matrices)),
        checks_value(&[
            "three-reference-classes",
            "ports-not-ambient-access",
            "semantics-extension-owned",
            "conformance-not-correctness-proof",
        ]),
    ])
}

fn reference_matrix_value(matrix: &ReferenceSystemMatrix) -> preserves::IOValue {
    let semantics = matrix
        .semantics
        .iter()
        .map(|ownership| {
            crate::codec::record("semantic-ownership", vec![
                crate::codec::string(ownership.semantic.as_str()),
                crate::codec::string(ownership.owner.as_str()),
            ])
        })
        .collect::<Vec<_>>();
    crate::codec::record("fabric-reference-matrix-v1", vec![
        crate::codec::string(FABRIC_REFERENCE_MATRIX_SCHEMA),
        field("system", crate::codec::string(matrix.system.as_str())),
        field("capabilities", strings_value(matrix.capabilities.iter().map(|capability| capability.as_str()))),
        field("semantics", crate::codec::sequence(semantics)),
        field("ambient-accesses", strings_value(matrix.ambient_accesses.iter().map(String::as_str))),
        field("non-claims", strings_value(matrix.non_claims.iter().map(|non_claim| non_claim.as_str()))),
    ])
}

pub(super) fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    crate::codec::record(label, vec![value])
}

pub(super) fn strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    crate::codec::sequence(values.into_iter().map(crate::codec::string).collect())
}

pub(super) fn optional_string_value(value: Option<&str>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::string(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn checks_value(checks: &[&str]) -> preserves::IOValue {
    field("checks", strings_value(checks.iter().copied()))
}

pub(super) fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("{label} validation denied: {issues:?}"))
}
