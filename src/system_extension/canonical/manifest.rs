pub(super) const MAX_CANONICAL_EXTENSION_ITEMS: usize = 128;
pub(super) const MAX_READBACK_IDENTIFIER_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedManifest {
    manifest: super::AdmittedSystemExtensionManifest,
    manifest_ref: String,
    value: preserves::IOValue,
    tier_admission_ref: String,
    required_port_bindings: Vec<crate::fabric::CanonicalPortBinding>,
    optional_port_bindings: Vec<crate::fabric::CanonicalPortBinding>,
}

impl AdmittedManifest {
    pub fn manifest(&self) -> &super::AdmittedSystemExtensionManifest {
        &self.manifest
    }

    pub fn manifest_ref(&self) -> &str {
        &self.manifest_ref
    }

    pub fn value(&self) -> &preserves::IOValue {
        &self.value
    }

    pub fn tier_admission_ref(&self) -> &str {
        &self.tier_admission_ref
    }

    pub fn required_port_bindings(&self) -> &[crate::fabric::CanonicalPortBinding] {
        &self.required_port_bindings
    }

    pub fn optional_port_bindings(&self) -> &[crate::fabric::CanonicalPortBinding] {
        &self.optional_port_bindings
    }

    pub fn all_binding_refs(&self) -> impl Iterator<Item = &str> {
        self.required_port_bindings
            .iter()
            .chain(self.optional_port_bindings.iter())
            .map(|binding| binding.binding_ref.as_str())
    }

    pub fn binding_for(&self, key: &crate::fabric::FabricPortKey) -> Option<&crate::fabric::CanonicalPortBinding> {
        self.required_port_bindings
            .iter()
            .chain(self.optional_port_bindings.iter())
            .find(|binding| binding.binding.key == *key)
    }
}

// r[impl molten.system_extension.manifest]
// r[impl molten.system_extension.typed_effects]
pub fn admit_manifest(
    input: &super::SystemExtensionManifestInput,
    descriptors: &[crate::fabric::FabricPortDescriptor],
    tier: &crate::fabric::CanonicalExtensionTierAdmission,
    admitted_execution_profiles: &[super::ExecutionProfile],
) -> crate::failures::Result<AdmittedManifest> {
    let registry = crate::fabric::build_fabric_port_registry(descriptors)
        .map_err(|issues| super::inspect::validation_error("system-extension fabric registry", &issues))?;
    let manifest = super::admit_system_extension_manifest(input, super::SystemExtensionAdmissionContext {
        registry: &registry,
        tier_admission: &tier.admission,
        admitted_execution_profiles,
    })
    .map_err(|issues| super::inspect::validation_error("system-extension manifest", &issues))?;

    let mut required_port_bindings = Vec::with_capacity(manifest.required_port_requirements.len());
    for requirement in &manifest.required_port_requirements {
        required_port_bindings.push(crate::fabric::resolve_canonical_port_binding(descriptors, requirement)?);
    }
    let mut optional_port_bindings = Vec::with_capacity(manifest.optional_port_bindings.len());
    for binding in &manifest.optional_port_bindings {
        let requirement = manifest
            .optional_port_requirements
            .iter()
            .find(|requirement| {
                requirement.port_id == binding.key.port_id && requirement.version == binding.key.version
            })
            .ok_or_else(|| {
                crate::failures::Failure::invalid_harness(format!(
                    "optional binding {}@{} has no admitted requirement",
                    binding.key.port_id, binding.key.version
                ))
            })?;
        optional_port_bindings.push(crate::fabric::resolve_canonical_port_binding(descriptors, requirement)?);
    }
    required_port_bindings.sort_by(|left, right| left.binding.key.cmp(&right.binding.key));
    optional_port_bindings.sort_by(|left, right| left.binding.key.cmp(&right.binding.key));

    let value =
        encode_descriptor_value(&manifest, &tier.admission_ref, &required_port_bindings, &optional_port_bindings);
    let manifest_ref = crate::codec::canonical_hash(&value)?;
    debug_assert_eq!(required_port_bindings.len(), manifest.required_port_requirements.len());
    debug_assert!(!manifest_ref.is_empty());
    Ok(AdmittedManifest {
        manifest,
        manifest_ref,
        value,
        tier_admission_ref: tier.admission_ref.clone(),
        required_port_bindings,
        optional_port_bindings,
    })
}

fn encode_descriptor_value(
    manifest: &super::AdmittedSystemExtensionManifest,
    tier_admission_ref: &str,
    required_bindings: &[crate::fabric::CanonicalPortBinding],
    optional_bindings: &[crate::fabric::CanonicalPortBinding],
) -> preserves::IOValue {
    crate::codec::record("system-extension-manifest-v1", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_MANIFEST_SCHEMA),
        super::inspect::field("extension-id", crate::codec::string(&manifest.extension_id)),
        super::inspect::field("service-id", crate::codec::string(&manifest.service_id)),
        super::inspect::field("implementation-ref", crate::codec::string(&manifest.implementation_ref)),
        super::inspect::field(
            "callbacks",
            super::inspect::strings_value(manifest.callbacks.iter().map(|callback| callback.as_str())),
        ),
        super::inspect::field(
            "required-port-binding-refs",
            super::inspect::strings_value(required_bindings.iter().map(|binding| binding.binding_ref.as_str())),
        ),
        super::inspect::field(
            "optional-port-binding-refs",
            super::inspect::strings_value(optional_bindings.iter().map(|binding| binding.binding_ref.as_str())),
        ),
        super::inspect::field(
            "capability-refs",
            super::inspect::strings_value(manifest.capability_refs.iter().map(String::as_str)),
        ),
        super::inspect::field(
            "policy-refs",
            super::inspect::strings_value(manifest.policy_refs.iter().map(String::as_str)),
        ),
        super::inspect::field(
            "provenance-refs",
            super::inspect::strings_value(manifest.provenance_refs.iter().map(String::as_str)),
        ),
        super::inspect::field("resource-envelope", super::inspect::resource_envelope_value(&manifest.resources)),
        super::inspect::field("execution-profile", crate::codec::string(manifest.execution_profile.as_str())),
        super::inspect::field("state-schema", crate::codec::string(&manifest.state_schema)),
        super::inspect::field(
            "compatible-state-schemas",
            super::inspect::strings_value(manifest.compatible_state_schemas.iter().map(String::as_str)),
        ),
        super::inspect::field("evidence-profile-ref", crate::codec::string(&manifest.evidence_profile_ref)),
        super::inspect::field("tier-admission-ref", crate::codec::string(tier_admission_ref)),
        super::inspect::field("initial-generation", crate::codec::u64_value(manifest.initial_generation.get())),
        super::inspect::field(
            "non-claims",
            super::inspect::strings_value(manifest.non_claims.iter().map(|non_claim| non_claim.as_str())),
        ),
        super::inspect::checks_value(&[
            "canonical-system-extension-manifest",
            "system-tier-admitted",
            "ports-exactly-bound",
            "capabilities-not-artifact-possession",
            "plugin-metadata-not-system-extension-admission",
            "execution-profile-no-fallback",
        ]),
    ])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleReceipt {
    pub receipt_ref: String,
    pub previous: super::LifecycleState,
    pub next: super::LifecycleState,
    pub event: super::LifecycleEvent,
    pub value: preserves::IOValue,
}

pub(crate) struct LifecycleReceiptInput<'a> {
    pub(crate) manifest_ref: &'a str,
    pub(crate) extension_id: &'a str,
    pub(crate) service_id: &'a str,
    pub(crate) previous: &'a super::LifecycleState,
    pub(crate) next: &'a super::LifecycleState,
    pub(crate) event: &'a super::LifecycleEvent,
    pub(crate) usage: super::ResourceUsage,
}

pub(crate) fn lifecycle_receipt(input: LifecycleReceiptInput<'_>) -> crate::failures::Result<LifecycleReceipt> {
    let LifecycleReceiptInput {
        manifest_ref,
        extension_id,
        service_id,
        previous,
        next,
        event,
        usage,
    } = input;
    let value = crate::codec::record("system-extension-lifecycle-v2", vec![
        crate::codec::string(super::SYSTEM_EXTENSION_LIFECYCLE_SCHEMA),
        super::inspect::field("manifest-ref", crate::codec::string(manifest_ref)),
        super::inspect::field("extension-id", crate::codec::string(extension_id)),
        super::inspect::field("service-id", crate::codec::string(service_id)),
        super::inspect::field("event", crate::codec::string(event.kind.as_str())),
        super::inspect::field("event-generation", crate::codec::u64_value(event.generation.get())),
        super::inspect::field("previous-generation", crate::codec::u64_value(previous.generation.get())),
        super::inspect::field("next-generation", crate::codec::u64_value(next.generation.get())),
        super::inspect::field("event-incarnation", crate::codec::u64_value(event.incarnation.get())),
        super::inspect::field("previous-incarnation", crate::codec::u64_value(previous.incarnation.get())),
        super::inspect::field("next-incarnation", crate::codec::u64_value(next.incarnation.get())),
        super::inspect::field("previous-phase", crate::codec::string(previous.phase.as_str())),
        super::inspect::field("next-phase", crate::codec::string(next.phase.as_str())),
        super::inspect::field("restart-attempts", crate::codec::u64_value(next.restart_attempts)),
        super::inspect::field("health", crate::codec::string(next.health.as_str())),
        super::inspect::field("checkpoint-ref", super::inspect::optional_string(event.checkpoint_ref.as_deref())),
        super::inspect::field("failure-class", super::inspect::optional_failure(event.failure_class)),
        super::inspect::field("resource-usage", super::inspect::resource_usage_value(usage)),
        super::inspect::checks_value(&[
            "generation-fenced",
            "incarnation-fenced",
            "transition-law-validated",
            "logical-inputs-only",
            "receipt-is-not-consensus-or-durability-proof",
        ]),
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!manifest_ref.is_empty());
    Ok(LifecycleReceipt {
        receipt_ref,
        previous: previous.clone(),
        next: next.clone(),
        event: event.clone(),
        value,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CallbackExecutionDecision {
    Succeeded,
    ExecutorFailed,
    OutcomeDenied,
}

impl CallbackExecutionDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::ExecutorFailed => "executor-failed",
            Self::OutcomeDenied => "outcome-denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackReceipt {
    pub receipt_ref: String,
    pub execution_binding_ref: String,
    pub invocation: super::CallbackInvocation,
    pub decision: CallbackExecutionDecision,
    pub approved_effects: Vec<super::TypedEffectRequest>,
    pub value: preserves::IOValue,
}

pub(crate) struct CallbackReceiptInput<'a> {
    pub manifest_ref: &'a str,
    pub extension_id: &'a str,
    pub service_id: &'a str,
    pub execution_profile: super::ExecutionProfile,
    pub invocation: &'a super::CallbackInvocation,
    pub decision: CallbackExecutionDecision,
    pub outcome: Option<&'a super::CallbackOutcome>,
    pub diagnostic: Option<&'a str>,
}
