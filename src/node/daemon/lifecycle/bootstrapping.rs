//! Local and profile-backed node initialization.

pub fn init_local(
    input: &super::super::vocabulary::requests::InitInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Init> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    init_local_with_root(&root, input)
}

pub fn init_local_with_root(
    root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::InitInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Init> {
    super::super::store::storage::validate_node_id(input.node_id)?;
    verify_init_state(root).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("node init state verification failed: {error}"))
    })?;
    super::super::store::storage::ensure_state_layout(root).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("node init layout creation failed: {error}"))
    })?;
    let policy_refs = vec![super::super::store::storage::local_ref(
        "node-policy",
        crate::codec::FieldLabel(input.node_id),
    )?];
    let mut identity_config = crate::credential::Config::new(input.node_id, std::path::PathBuf::from("identity"));
    identity_config.policy_refs = policy_refs.clone();
    let identity_root = root.identity().map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("node init identity namespace failed: {error}"))
    })?;
    let identity_resolution =
        crate::credential::resolve_with_root(&identity_config, &identity_root).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("node init identity resolution failed: {error}"))
        })?;
    let identity = identity_resolution
        .identity
        .ok_or_else(|| crate::failures::Failure::invalid_harness("node daemon identity resolution denied"))?;
    let adapters = default_adapter_bindings(root).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("node init adapter binding failed: {error}"))
    })?;
    let local_ref = super::super::store::storage::local_ref;
    let capability_refs = vec![local_ref("node-capability", crate::codec::FieldLabel(input.node_id))?];
    let resource_refs = vec![local_ref("node-resource", crate::codec::FieldLabel(input.node_id))?];
    let effect_profile_refs = vec![local_ref(
        "node-effect-profile",
        crate::codec::FieldLabel(input.node_id),
    )?];
    let state_root_ref = super::super::store::storage::state_root_profile_ref(root)?;
    let profile_resolution =
        crate::node_profile_config_core::resolve_local_default(&crate::node_profile_config_core::LocalDefaultInput {
            identity_ref: identity.identity_ref.clone(),
            state_root_ref,
            adapters,
            policy_refs,
            capability_refs,
            resource_refs,
            effect_profile_refs,
        })?;
    let publish = |file: &str, value: &preserves::IOValue| -> crate::failures::Result<()> {
        super::super::store::storage::publish_preserves(
            root,
            &super::super::store::storage::fixed_node_path(file)?,
            value,
        )
    };
    publish(super::super::vocabulary::settings::CONFIG_FILE, &profile_resolution.config_value)?;
    publish(super::super::vocabulary::settings::PROFILE_RESOLUTION_FILE, &profile_resolution.resolution_value)?;
    publish(super::super::vocabulary::settings::IDENTITY_RECEIPT_FILE, &identity_resolution.receipt_value)?;
    publish(super::super::vocabulary::settings::IDENTITY_FILE, &identity.value)?;
    debug_assert!(!profile_resolution.config_ref.is_empty());
    debug_assert!(!identity.identity_ref.is_empty());
    Ok(super::super::vocabulary::outcomes::Init {
        config_ref: profile_resolution.config_ref,
        identity_ref: identity.identity_ref,
        identity_receipt_ref: identity_resolution.receipt_ref,
        profile_resolution_ref: profile_resolution.resolution_ref,
        config_value: profile_resolution.config_value,
        identity_receipt_value: identity_resolution.receipt_value,
        profile_resolution_value: profile_resolution.resolution_value,
    })
}

pub fn init_with_profile(
    input: &super::super::vocabulary::requests::ProfileInitInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Init> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    init_with_profile_and_root(&root, input)
}

pub fn init_with_profile_and_root(
    root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ProfileInitInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Init> {
    super::super::store::storage::validate_node_id(input.node_id)?;
    verify_init_state(root)?;
    super::super::store::storage::ensure_state_layout(root)?;
    let policy_refs = vec![super::super::store::storage::local_ref(
        "node-policy",
        crate::codec::FieldLabel(input.node_id),
    )?];
    let mut identity_config = crate::credential::Config::new(input.node_id, std::path::PathBuf::from("identity"));
    identity_config.policy_refs = policy_refs;
    let identity_root = root.identity()?;
    let identity_resolution = crate::credential::resolve_with_root(&identity_config, &identity_root)?;
    let identity = identity_resolution
        .identity
        .ok_or_else(|| crate::failures::Failure::invalid_harness("node daemon identity resolution denied"))?;
    let profile_resolution =
        crate::node_profile_config_core::resolve_backed(&crate::node_profile_config_core::BackedInput {
            identity_ref: identity.identity_ref.clone(),
            profile: input.profile.clone(),
            overrides: input.overrides.clone(),
        })?;
    if profile_resolution.decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node profile-backed init denied: {}",
            profile_resolution.diagnostics.join("; ")
        )));
    }
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONFIG_FILE)?,
        &profile_resolution.config_value,
    )?;
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::PROFILE_RESOLUTION_FILE)?,
        &profile_resolution.resolution_value,
    )?;
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::IDENTITY_RECEIPT_FILE)?,
        &identity_resolution.receipt_value,
    )?;
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::IDENTITY_FILE)?,
        &identity.value,
    )?;
    debug_assert_eq!(profile_resolution.decision, "pass");
    debug_assert!(!identity.identity_ref.is_empty());
    Ok(super::super::vocabulary::outcomes::Init {
        config_ref: profile_resolution.config_ref,
        identity_ref: identity.identity_ref,
        identity_receipt_ref: identity_resolution.receipt_ref,
        profile_resolution_ref: profile_resolution.resolution_ref,
        config_value: profile_resolution.config_value,
        identity_receipt_value: identity_resolution.receipt_value,
        profile_resolution_value: profile_resolution.resolution_value,
    })
}

fn verify_init_state(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<()> {
    let state = super::super::records::inspection::inspect_node_lifecycle_state_with_root(root)?;
    if state == super::super::records::inspection::NodeLifecycleState::Empty {
        return Ok(());
    }
    Err(crate::failures::Failure::invalid_harness(format!(
        "node daemon init denied: state root already has {state:?} lifecycle state; use an explicit reset before reinitializing"
    )))
}

fn default_adapter_bindings(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<Vec<crate::kernel::NodeAdapterBinding>> {
    let mut adapters = Vec::with_capacity(crate::kernel::REQUIRED_RUNTIME_ADAPTERS.len());
    for name in crate::kernel::REQUIRED_RUNTIME_ADAPTERS {
        let profile_ref = super::super::store::storage::local_ref(
            "node-adapter-profile",
            crate::codec::FieldLabel(&format!(
                "{}:{name}",
                super::super::store::storage::state_root_profile_ref(root)?
            )),
        )?;
        adapters.push(crate::kernel::node_adapter_binding(crate::kernel::NodeAdapterBindingInput {
            name,
            profile_ref: &profile_ref,
        })?);
    }
    Ok(adapters)
}
