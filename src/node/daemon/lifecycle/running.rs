//! Local run and status with the source gate and status requests.

/// Starts the node, refusing a previous run without a clean shutdown receipt.
pub fn run_local(
    input: &super::super::vocabulary::requests::RunInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    run_local_with_restart(input, super::super::vocabulary::requests::UncleanRestart::Deny)
}

/// Starts the node, treating a previous run without a clean shutdown receipt as `unclean_restart`
/// says.
pub fn run_local_with_restart(
    input: &super::super::vocabulary::requests::RunInput<'_>,
    unclean_restart: super::super::vocabulary::requests::UncleanRestart,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open_existing(input.state_root)?;
    let source = super::super::origin::load(&root)?;
    run_local_with_source(&root, source, unclean_restart)
}

pub fn run_local_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    let source = super::super::origin::load(root)?;
    run_local_with_source(root, source, super::super::vocabulary::requests::UncleanRestart::Deny)
}

/// Performs source admission without preparing, writing or activating node state.
pub fn admit_startup_source_gate_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<crate::kernel::ValidatedNodeSourceGate> {
    let source = super::super::origin::load(root)?;
    Ok(crate::kernel::ValidatedNodeSourceGate {
        binding_ref: source.binding_ref,
        gate_ref: source.gate_ref,
        validation_ref: source.validation_ref,
    })
}

#[cfg(test)]
pub(crate) fn run_local_fixture_for_tests(
    input: &super::super::vocabulary::requests::RunInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    let root = crate::node_state::DirectoryRoot::open_existing(input.state_root)?;
    run_local_with_root_fixture_for_tests(&root)
}

#[cfg(test)]
pub(crate) fn run_local_with_root_fixture_for_tests(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    run_local_with_source(
        root,
        super::super::origin::tests::fixture()?,
        super::super::vocabulary::requests::UncleanRestart::Deny,
    )
}

#[cfg(test)]
pub(crate) fn run_local_fixture_with_restart_for_tests(
    root: &crate::node_state::DirectoryRoot,
    unclean_restart: super::super::vocabulary::requests::UncleanRestart,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    run_local_with_source(root, super::super::origin::tests::fixture()?, unclean_restart)
}

/// Test-only validated gate over the explicit fixture source
/// `run_local_with_root_fixture_for_tests` starts a node with; no producer is authenticated.
#[cfg(test)]
pub(crate) fn fixture_source_gate_for_tests() -> crate::failures::Result<crate::kernel::ValidatedNodeSourceGate> {
    let source = super::super::origin::tests::fixture()?;
    Ok(crate::kernel::ValidatedNodeSourceGate {
        binding_ref: source.binding_ref,
        gate_ref: source.gate_ref,
        validation_ref: source.validation_ref,
    })
}

#[cfg(test)]
pub(in super::super) fn run_local_with_accepted_for_tests(
    root: &crate::node_state::DirectoryRoot,
    source: super::super::origin::Accepted,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    run_local_with_source(root, source, super::super::vocabulary::requests::UncleanRestart::Deny)
}

fn run_local_with_source(
    root: &crate::node_state::DirectoryRoot,
    source: super::super::origin::Accepted,
    unclean_restart: super::super::vocabulary::requests::UncleanRestart,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Run> {
    let config_value = super::super::store::storage::read_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONFIG_FILE)?,
    )?;
    let identity_receipt = super::super::store::storage::read_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::IDENTITY_RECEIPT_FILE)?,
    )?;
    let identity_receipt_ref = crate::codec::canonical_hash(&identity_receipt)?;
    let index_receipt_refs = super::super::store::storage::index_receipt_refs(root)?;
    let resource_receipt_refs = super::super::store::storage::resource_receipt_refs(root)?;
    let capability_receipt_refs = super::super::store::storage::capability_receipt_refs(root)?;
    let version_refs = vec![source.binding_ref.clone()];
    let profile_metadata_refs = super::super::store::storage::profile_metadata_refs(root)?;
    let admitted_gate = crate::kernel::ValidatedNodeSourceGate {
        binding_ref: source.binding_ref.clone(),
        gate_ref: source.gate_ref.clone(),
        validation_ref: source.validation_ref.clone(),
    };
    let run = crate::kernel::start_node_runtime_with_source_gate(
        &crate::kernel::NodeRuntimeStartInput {
            config_value,
            identity_receipt_ref,
            index_receipt_refs,
            source_gate_receipt_refs: vec![source.gate_ref],
            source_gate_receipt_values: vec![source.gate_value],
            profile_metadata_refs,
            capability_receipt_refs,
            resource_receipt_refs,
            version_refs,
        },
        &admitted_gate,
    )?;
    if run.decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node daemon startup denied receipt={}",
            run.startup_receipt.receipt_ref
        )));
    }
    super::super::store::storage::ensure_state_layout(root)?;
    let unclean_classification_ref =
        super::super::records::inspection::verify_restart_state(root, unclean_restart, &source.binding_ref)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::storage::fixed_node_path("source-binding-validation.preserves")?,
        &source.validation_value,
    )?;
    for (adapter, value) in run.adapter_receipts.iter().zip(run.adapter_receipt_values.iter()) {
        let path = super::super::store::paths::node_leaf_path(super::super::store::paths::NodeLeaf {
            base: "receipts",
            leaf: &format!("adapter-start-{}.preserves", adapter.name),
        })?;
        super::super::store::storage::write_preserves(root, &path, value)?;
    }
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)?,
        &run.startup_receipt.value,
    )?;
    let startup_ref = run.startup_receipt.receipt_ref.clone();
    super::super::store::leases::write_active_lock(root, &startup_ref)?;
    super::super::store::storage::import_artifact(root, &run.startup_receipt.value)?;
    Ok(super::super::vocabulary::outcomes::Run {
        startup_ref,
        startup_value: run.startup_receipt.value,
        adapter_receipt_refs: run.adapter_receipts,
        unclean_classification_ref,
    })
}

pub fn status_local(
    input: &super::super::vocabulary::requests::StatusInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Status> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open_existing(input.state_root)?;
    status_local_with_root(&root)
}

pub fn status_local_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Status> {
    let request = status_request()?;
    status_local_node_with_request(root, &request)
}

pub(in super::super) fn status_local_node_with_request(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
) -> crate::failures::Result<super::super::vocabulary::outcomes::Status> {
    let startup_value = super::super::store::storage::read_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)?,
    )?;
    let startup = crate::kernel::parse_node_startup_receipt(&startup_value)?;
    let observations = super::super::store::tracking::read_node_run_observations(root, &startup.receipt_ref)?;
    let control = super::super::store::tracking::completed_node_run_control(root, &observations)?;
    let lifecycle = observations.classify("shutdown", control.as_ref(), false);
    let shutdown_ref = match lifecycle.lifecycle {
        crate::kernel::NodeRunLifecycle::Active => None,
        crate::kernel::NodeRunLifecycle::Stopped => observations.shutdown_receipt.map(|shutdown| shutdown.receipt_ref),
        crate::kernel::NodeRunLifecycle::Unresolved => {
            return Err(crate::failures::Failure::invalid_harness(
                "node status has unresolved current-run observations",
            ));
        }
    };
    let status = if shutdown_ref.is_some() { "stopped" } else { "running" }.to_string();
    let health_value = crate::kernel::node_health_receipt_value(&crate::kernel::HealthReceiptValueInput {
        decision: "pass",
        startup_receipt_ref: &startup.receipt_ref,
        shutdown_receipt_ref: shutdown_ref.as_deref(),
        adapter_receipts: &startup.adapters,
        index_receipt_refs: &super::super::store::storage::index_receipt_refs(root)?,
        head_refs: std::slice::from_ref(&startup.receipt_ref),
        open_job_refs: &[],
        replay_is_eligible: shutdown_ref.is_some(),
        diagnostics: &[],
    })?;
    let health_ref = crate::codec::canonical_hash(&health_value)?;
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::HEALTH_FILE)?,
        &health_value,
    )
    .map_err(|error| health_write_error(error, &startup))?;
    super::super::store::storage::import_artifact(root, &health_value)?;
    let control_receipt_value = super::super::route::gating::control_receipt_for_request(
        root,
        request,
        &startup.receipt_ref,
        std::slice::from_ref(&health_ref),
        &[],
    )?;
    let control_receipt_ref = crate::codec::canonical_hash(&control_receipt_value)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_STATUS_FILE)?,
        &control_receipt_value,
    )?;
    super::super::store::storage::import_artifact(root, &control_receipt_value)?;
    Ok(super::super::vocabulary::outcomes::Status {
        health_ref,
        control_receipt_ref,
        health_value,
        control_receipt_value,
        status,
    })
}

fn health_write_error(
    error: crate::failures::Failure,
    startup: &crate::kernel::NodeStartupReceipt,
) -> crate::failures::Failure {
    match error {
        crate::failures::Failure::NodeStateWriteOpenDenied { path, errno }
            if path == super::super::vocabulary::settings::HEALTH_FILE =>
        {
            if let [binding_ref] = startup.version_refs.as_slice() {
                crate::failures::Failure::NodeStatusHealthOpenDenied {
                    path,
                    errno,
                    startup_ref: startup.receipt_ref.clone(),
                    config_ref: startup.config_ref.clone(),
                    binding_ref: binding_ref.clone(),
                }
            } else {
                crate::failures::Failure::invalid_harness("node status health denial lacks one selected source binding")
            }
        }
        other => other,
    }
}

pub(in super::super) fn status_request() -> crate::failures::Result<crate::kernel::ControlRequest> {
    control_request("status")
}

pub(in super::super) fn shutdown_request() -> crate::failures::Result<crate::kernel::ControlRequest> {
    control_request("shutdown")
}

fn control_request(operation: &str) -> crate::failures::Result<crate::kernel::ControlRequest> {
    let authority_refs = vec![super::super::store::storage::local_ref(
        "node-control-authority",
        crate::codec::FieldLabel(operation),
    )?];
    let policy_refs = vec![super::super::store::storage::local_ref(
        "node-control-policy",
        crate::codec::FieldLabel(operation),
    )?];
    let resource_refs = vec![super::super::store::storage::local_ref(
        "node-control-resource",
        crate::codec::FieldLabel(operation),
    )?];
    let value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation,
        target_ref: None,
        payload_ref: None,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &[],
    })?;
    crate::kernel::parse_control_request(&value)
}
