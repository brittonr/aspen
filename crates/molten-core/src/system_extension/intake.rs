#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
const REQUIRED_LIFECYCLE_CALLBACK_COUNT: usize = 4;

pub const REQUIRED_LIFECYCLE_CALLBACKS: [super::CallbackKind; REQUIRED_LIFECYCLE_CALLBACK_COUNT] = [
    super::CallbackKind::Initialize,
    super::CallbackKind::Start,
    super::CallbackKind::Drain,
    super::CallbackKind::Shutdown,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemExtensionManifestInput {
    pub schema: String,
    pub extension_id: String,
    pub service_id: String,
    pub implementation_ref: String,
    pub callback_groups: Vec<String>,
    pub required_ports: Vec<crate::fabric::FabricPortRequirement>,
    pub optional_ports: Vec<crate::fabric::FabricPortRequirement>,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub resources: super::ResourceEnvelope,
    pub recovery_group: Option<super::RecoveryGroupDeclaration>,
    pub execution_profile: super::ExecutionProfile,
    pub state_schema: String,
    pub compatible_state_schemas: Vec<String>,
    pub evidence_profile_ref: String,
    pub initial_generation: super::Generation,
    pub non_claims: Vec<super::SystemExtensionNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedSystemExtensionManifest {
    pub extension_id: String,
    pub service_id: String,
    pub implementation_ref: String,
    pub callbacks: Vec<super::CallbackKind>,
    pub required_port_requirements: Vec<crate::fabric::FabricPortRequirement>,
    pub optional_port_requirements: Vec<crate::fabric::FabricPortRequirement>,
    pub required_port_bindings: Vec<crate::fabric::FabricPortBinding>,
    pub optional_port_bindings: Vec<crate::fabric::FabricPortBinding>,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub resources: super::ResourceEnvelope,
    pub recovery_group: Option<super::RecoveryGroupDeclaration>,
    pub execution_profile: super::ExecutionProfile,
    pub state_schema: String,
    pub compatible_state_schemas: Vec<String>,
    pub evidence_profile_ref: String,
    pub initial_generation: super::Generation,
    pub non_claims: Vec<super::SystemExtensionNonClaim>,
}

impl AdmittedSystemExtensionManifest {
    pub fn declares_callback(&self, callback: super::CallbackKind) -> bool {
        self.callbacks.contains(&callback)
    }

    pub fn all_port_requirements(&self) -> impl Iterator<Item = &crate::fabric::FabricPortRequirement> {
        self.required_port_requirements.iter().chain(self.optional_port_requirements.iter())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SystemExtensionAdmissionContext<'a> {
    pub registry: &'a crate::fabric::FabricPortRegistry,
    pub tier_admission: &'a crate::fabric::ExtensionTierAdmission,
    pub admitted_execution_profiles: &'a [super::ExecutionProfile],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestIssue {
    SchemaMismatch {
        actual: String,
        expected: String,
    },
    MalformedIdentifier {
        field: &'static str,
        value: String,
    },
    MalformedRef {
        field: &'static str,
        value: String,
    },
    EmptyRefSet(&'static str),
    TooManyItems {
        field: &'static str,
        actual: usize,
        maximum: usize,
    },
    DuplicateItem(&'static str),
    UnknownCallback(String),
    MissingLifecycleCallback(super::CallbackKind),
    MissingRequiredPort,
    DuplicatePortKey(crate::fabric::FabricPortKey),
    RequiredPortDenied {
        key: crate::fabric::FabricPortKey,
        issues: Vec<crate::fabric::FabricPortIssue>,
    },
    OptionalPortDenied {
        key: crate::fabric::FabricPortKey,
        issues: Vec<crate::fabric::FabricPortIssue>,
    },
    PortAuthorityNotAdmitted {
        key: crate::fabric::FabricPortKey,
        authority: crate::fabric::FabricAuthority,
    },
    WrongExtensionTier(crate::fabric::ExtensionTier),
    IncompleteTierAdmission,
    ExecutionProfileNotAdmitted(super::ExecutionProfile),
    StateSchemaNotSelfCompatible(String),
    InitialGenerationMismatch {
        actual: super::Generation,
        expected: super::Generation,
    },
    Resource(super::ResourceIssue),
    RecoveryGroup(super::RecoveryGroupIssue),
    MissingNonClaim(super::SystemExtensionNonClaim),
}

// r[impl molten.system_extension.manifest]
// r[impl molten.system_extension.execution_profiles]
pub fn admit_system_extension_manifest(
    input: &SystemExtensionManifestInput,
    context: SystemExtensionAdmissionContext<'_>,
) -> Result<AdmittedSystemExtensionManifest, Vec<ManifestIssue>> {
    let mut issues = Vec::new();
    super::governance::checks::validate_manifest_identity(input, &mut issues);
    let callbacks = super::governance::checks::validate_callbacks(input, &mut issues);
    super::governance::checks::validate_tier(context.tier_admission, &mut issues);
    super::governance::checks::validate_profile(input, context.admitted_execution_profiles, &mut issues);
    super::governance::checks::validate_refs(input, &mut issues);
    super::governance::checks::validate_state(input, &mut issues);
    super::governance::checks::validate_non_claims(input, &mut issues);
    issues.extend(super::validate_resource_envelope(&input.resources).into_iter().map(ManifestIssue::Resource));
    if let Some(group) = &input.recovery_group {
        // r[impl molten.system_extension.recovery_groups]
        issues.extend(super::validate_recovery_group(group).into_iter().map(ManifestIssue::RecoveryGroup));
    }
    let (required_bindings, optional_bindings) = super::governance::checks::validate_ports(input, context, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut callbacks = callbacks;
    callbacks.sort();
    let mut required_port_requirements = input.required_ports.clone();
    required_port_requirements.sort_by_key(requirement_key);
    let mut optional_port_requirements = input.optional_ports.clone();
    optional_port_requirements.sort_by_key(requirement_key);
    let mut capability_refs = sorted(input.capability_refs.clone());
    let mut policy_refs = sorted(input.policy_refs.clone());
    let mut provenance_refs = sorted(input.provenance_refs.clone());
    let mut compatible_state_schemas = sorted(input.compatible_state_schemas.clone());
    let mut non_claims = input.non_claims.clone();
    non_claims.sort();
    capability_refs.dedup();
    policy_refs.dedup();
    provenance_refs.dedup();
    compatible_state_schemas.dedup();
    debug_assert_eq!(required_bindings.len(), required_port_requirements.len());
    debug_assert!(compatible_state_schemas.contains(&input.state_schema));
    Ok(AdmittedSystemExtensionManifest {
        extension_id: input.extension_id.clone(),
        service_id: input.service_id.clone(),
        implementation_ref: input.implementation_ref.clone(),
        callbacks,
        required_port_requirements,
        optional_port_requirements,
        required_port_bindings: required_bindings,
        optional_port_bindings: optional_bindings,
        capability_refs,
        policy_refs,
        provenance_refs,
        resources: input.resources.clone(),
        recovery_group: input.recovery_group.clone(),
        execution_profile: input.execution_profile,
        state_schema: input.state_schema.clone(),
        compatible_state_schemas,
        evidence_profile_ref: input.evidence_profile_ref.clone(),
        initial_generation: input.initial_generation,
        non_claims,
    })
}

pub(super) fn requirement_key(requirement: &crate::fabric::FabricPortRequirement) -> crate::fabric::FabricPortKey {
    crate::fabric::FabricPortKey {
        port_id: requirement.port_id.clone(),
        version: requirement.version.clone(),
    }
}

fn sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values
}
