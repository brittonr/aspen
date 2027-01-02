use molten_core::coordination_delivery::*;

pub const DELIVERY_HOST_BINDING_SCHEMA: &str = "molten.coordination-delivery-host-binding.v1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BindingFacts {
    pub schema: String,
    pub system_extension_manifest_ref: String,
    pub extension_id: String,
    pub service_id: String,
    pub service_generation: u64,
    pub lifecycle_running: bool,
    pub port_bindings: std::collections::BTreeMap<String, String>,
}

/// Read-only projection seam for an admitted system-extension manifest.
pub trait AdmittedManifestRef {
    fn manifest(&self) -> &molten_core::system_extension::AdmittedSystemExtensionManifest;
    fn manifest_ref(&self) -> &str;
    fn required_port_binding_refs(&self) -> std::collections::BTreeSet<&str>;
}

/// Whether the hosting system-extension lifecycle is currently running.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ExtensionLifecycle {
    Running,
    Inactive,
}

// r[impl molten.coordination_delivery.consistency_durability]
pub fn project_binding(
    admitted: &impl AdmittedManifestRef,
    active_generation: u64,
    lifecycle: ExtensionLifecycle,
    delivery: &DispatchManifest,
) -> Result<BindingFacts, DispatchError> {
    let system = admitted.manifest();
    let admitted_binding_refs = admitted.required_port_binding_refs();
    let is_identity_matched = system.extension_id == delivery.extension_id
        && system.service_id == delivery.service_id
        && system.implementation_ref == delivery.implementation_ref;
    let is_policy_and_ports_matched = system.policy_refs.contains(&delivery.policy_ref)
        && delivery.port_bindings.values().all(|reference| admitted_binding_refs.contains(reference.as_str()));
    if !is_identity_matched || !is_policy_and_ports_matched {
        return Err(DispatchError::HostBindingMismatch);
    }
    let facts = BindingFacts {
        schema: DELIVERY_HOST_BINDING_SCHEMA.to_string(),
        system_extension_manifest_ref: admitted.manifest_ref().to_string(),
        extension_id: system.extension_id.clone(),
        service_id: system.service_id.clone(),
        service_generation: active_generation,
        lifecycle_running: matches!(lifecycle, ExtensionLifecycle::Running),
        port_bindings: delivery.port_bindings.clone(),
    };
    validate_binding(&facts, delivery)?;
    debug_assert_eq!(facts.extension_id, delivery.extension_id);
    debug_assert!(facts.lifecycle_running);
    Ok(facts)
}

pub fn validate_binding(facts: &BindingFacts, delivery: &DispatchManifest) -> Result<(), DispatchError> {
    let is_header_valid =
        facts.schema == DELIVERY_HOST_BINDING_SCHEMA && !facts.system_extension_manifest_ref.is_empty();
    let is_identity_matched = facts.extension_id == delivery.extension_id
        && facts.service_id == delivery.service_id
        && facts.service_generation == delivery.service_generation;
    let is_bindings_matched = facts.port_bindings == delivery.port_bindings;
    if !is_header_valid || !is_identity_matched || !is_bindings_matched {
        return Err(DispatchError::HostBindingMismatch);
    }
    if !facts.lifecycle_running {
        return Err(DispatchError::HostNotRunning);
    }
    Ok(())
}
