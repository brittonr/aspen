//! Separate current operator admission for concrete collaboration effects.
//! Producer requests are public; neither source receipts nor config possession grant authority.

pub struct RouteInput<'a> {
    pub binding: &'a super::config::Binding,
    pub actual_binding: &'a crate::fabric::CanonicalPortBinding,
    pub effect: &'a crate::system_extension::TypedEffectRequest,
}

pub struct Gate {
    current: crate::node_service_host::authority::Current<crate::fabric_time::LiveClockAdapter>,
    bundle_ref: String,
    config_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateRefs<'a> {
    pub bundle_ref: &'a str,
    pub config_ref: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallRefs<'a> {
    pub bundle_ref: &'a str,
    pub config_ref: &'a str,
    pub source_ref: &'a str,
}

// r[impl molten.system_extension.native_effect_authority]
impl Gate {
    /// Opens only independently provisioned operator trust, without creating effect resources.
    pub fn open(root: &crate::node_state::DirectoryRoot, refs: GateRefs<'_>) -> crate::failures::Result<Self> {
        crate::codec::ContentRef::parse(refs.config_ref)?;
        Ok(Self {
            current: crate::node_service_host::authority::Current::open(
                root,
                refs.bundle_ref,
                crate::world_witness::live_clock()?,
            )?,
            bundle_ref: refs.bundle_ref.to_owned(),
            config_ref: refs.config_ref.to_owned(),
        })
    }

    pub fn admit_install(&mut self, source_ref: &str, tick: u64) -> crate::failures::Result<String> {
        let request = install_request(
            InstallRefs {
                bundle_ref: &self.bundle_ref,
                config_ref: &self.config_ref,
                source_ref,
            },
            tick,
        )?;
        self.admit(&request)
    }

    /// Rechecks current signed authority on every route, immediately before the caller queues it.
    /// This receipt is admission only: it is neither queue acceptance nor a committed effect.
    pub fn admit_route(&mut self, input: RouteInput<'_>, tick: u64) -> crate::failures::Result<String> {
        let request = route_request(
            GateRefs {
                bundle_ref: &self.bundle_ref,
                config_ref: &self.config_ref,
            },
            input,
            tick,
        )?;
        self.admit(&request)
    }

    fn admit(&mut self, request: &crate::node_service_hosting::OperationRequest) -> crate::failures::Result<String> {
        let authority_ref = crate::node_service_hosting::AuthorityPort::admit(&mut self.current, request)?;
        let request_ref = crate::node_service_host::authority::request_ref(&self.bundle_ref, request)?;
        crate::codec::canonical_hash(&crate::codec::record("node-service-host-effect-admitted-v1", vec![
            crate::codec::string(request_ref),
            crate::codec::string(authority_ref),
            crate::codec::string("admission-not-queued-not-committed"),
        ]))
    }
}

/// Exact request for independent signing through `authority::sign_credential`.
/// The source validation reference is provenance, not an effect capability.
pub fn install_request(
    refs: InstallRefs<'_>,
    tick: u64,
) -> crate::failures::Result<crate::node_service_hosting::OperationRequest> {
    for reference in [refs.bundle_ref, refs.config_ref, refs.source_ref] {
        crate::codec::ContentRef::parse(reference)?;
    }
    let input_ref = crate::codec::canonical_hash(&crate::codec::record("node-service-host-install-effects-v1", vec![
        crate::codec::string(refs.bundle_ref),
        crate::codec::string(refs.config_ref),
        crate::codec::string(refs.source_ref),
        crate::codec::u64_value(tick),
    ]))?;
    Ok(crate::node_service_hosting::OperationRequest {
        operation: "install-effects".to_owned(),
        subject: refs.config_ref.to_owned(),
        logical_tick: tick,
        state_ref: refs.config_ref.to_owned(),
        input_ref,
    })
}

/// Pure exact route projection, usable before delivery by an independent grant producer.
/// The binding hash includes service/manifest, scope, policy, resource and installation.
pub fn route_request(
    refs: GateRefs<'_>,
    input: RouteInput<'_>,
    tick: u64,
) -> crate::failures::Result<crate::node_service_hosting::OperationRequest> {
    for reference in [refs.bundle_ref, refs.config_ref, &input.effect.request_ref] {
        crate::codec::ContentRef::parse(reference)?;
    }
    validate_route(&input)?;
    let binding_ref = super::config::binding_ref(input.binding)?;
    let effect = input.effect;
    let input_ref = crate::codec::canonical_hash(&crate::codec::record("node-service-host-route-effect-v1", vec![
        crate::codec::string(refs.bundle_ref),
        crate::codec::string(refs.config_ref),
        crate::codec::string(binding_ref),
        crate::codec::string(&input.actual_binding.binding_ref),
        crate::codec::string(&input.binding.service_id),
        crate::codec::string(&effect.operation),
        crate::codec::string(&effect.input_schema_ref),
        crate::codec::string(&effect.output_schema_ref),
        crate::codec::string(&effect.request_ref),
        crate::codec::u64_value(effect.generation.get()),
        crate::codec::u64_value(effect.incarnation.get()),
        crate::codec::u64_value(effect.accounted_bytes),
        crate::codec::u64_value(tick),
    ]))?;
    debug_assert!(!input.actual_binding.binding_ref.is_empty());
    debug_assert!(!input_ref.is_empty());
    Ok(crate::node_service_hosting::OperationRequest {
        operation: "route-effect".to_owned(),
        subject: input.binding.service_id.clone(),
        logical_tick: tick,
        state_ref: refs.config_ref.to_owned(),
        input_ref,
    })
}

fn validate_route(input: &RouteInput<'_>) -> crate::failures::Result<()> {
    let configured = input.binding;
    let actual = input.actual_binding;
    let effect = input.effect;
    let crate::system_extension::EffectTarget::FabricPort(key) = &effect.target else {
        return Err(denied());
    };
    let is_binding_match = actual.binding_ref == configured.port_binding_ref && actual.binding.key == *key;
    let is_configured_port = key.port_id == configured.port_id && key.version == configured.port_version;
    let is_configured_op = effect.operation == configured.operation && effect.generation.get() == configured.generation;
    if !is_binding_match || !is_configured_port || !is_configured_op {
        return Err(denied());
    }
    let is_commit_port = key.port_id == crate::collaboration_scope::COMMIT_PORT_ID
        && key.version == crate::collaboration_scope::COMMIT_PORT_VERSION
        && effect.operation == crate::collaboration_scope::COMMIT_OPERATION;
    let is_commit_schemas = effect.input_schema_ref == crate::collaboration_scope::COMMIT_INPUT_SCHEMA
        && effect.output_schema_ref == crate::collaboration_scope::COMMIT_OUTPUT_SCHEMA;
    if !is_commit_port || !is_commit_schemas {
        return Err(denied());
    }
    debug_assert!(is_binding_match && is_configured_port && is_configured_op);
    debug_assert!(is_commit_port && is_commit_schemas);
    validate_metadata(actual)
}

// A CanonicalPortBinding contains public mutable raw metadata as well as its claimed
// digest. Verify both, rather than accepting a correct reference alongside substituted fields.
fn validate_metadata(actual: &crate::fabric::CanonicalPortBinding) -> crate::failures::Result<()> {
    if crate::codec::canonical_hash(&actual.binding_value)? != actual.binding_ref
        || crate::codec::canonical_hash(&actual.descriptor_value)? != actual.descriptor_ref
        || crate::codec::canonical_hash(&actual.registry_value)? != actual.registry_ref
    {
        return Err(denied());
    }
    let fields = crate::codec::simple_record_fields(&actual.binding_value, "fabric-port-binding-v1", 10)?;
    if crate::codec::required_string_field(&fields[0], "binding schema")? != crate::fabric::FABRIC_PORT_BINDING_SCHEMA {
        return Err(denied());
    }
    let binding = &actual.binding;
    for (position, name, expected) in [
        (1, "port-id", binding.key.port_id.as_str()),
        (2, "version", binding.key.version.as_str()),
        (3, "class", binding.class.as_str()),
        (4, "implementation-profile", binding.implementation_profile.as_str()),
        (5, "descriptor-ref", actual.descriptor_ref.as_str()),
        (6, "registry-ref", actual.registry_ref.as_str()),
    ] {
        let value = crate::codec::value_to_iovalue(&fields[position]);
        let field = crate::codec::simple_record_fields(&value, name, 1)?;
        if crate::codec::required_string_field(&field[0], name)? != expected {
            return Err(denied());
        }
    }
    validate_strings(&fields[7], "conformance-refs", binding.conformance_refs.iter().map(String::as_str))?;
    validate_strings(&fields[8], "non-claims", binding.non_claims.iter().map(|claim| claim.as_str()))?;
    debug_assert!(!actual.binding_ref.is_empty());
    debug_assert!(!actual.descriptor_ref.is_empty());
    Ok(())
}

fn validate_strings<'a>(
    value: &preserves::Value<preserves::IOValue>,
    name: &str,
    expected: impl Iterator<Item = &'a str>,
) -> crate::failures::Result<()> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, name, 1)?;
    let actual = crate::codec::value_to_iovalue(&fields[0]);
    let expected = crate::codec::sequence(expected.map(crate::codec::string).collect());
    if actual != expected {
        return Err(denied());
    }
    Ok(())
}

fn denied() -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness("service host concrete effect authority denied")
}
