//! Current-run bindings and observations.

pub(in super::super) const CURRENT_RUN_FILE: &str = "control/current-run.preserves";

pub(in super::super) const CURRENT_RUN_SHUTDOWN_FILE: &str = "control/current-run-shutdown.preserves";

/// Terminal observation of a run recovered by an unclean-run classification instead of a shutdown.
pub(in super::super) const CURRENT_RUN_CLASSIFICATION_FILE: &str = "control/current-run-classification.preserves";

#[derive(Debug)]
pub(in super::super) struct ObservedControlDispatch {
    pub(in super::super) dispatch: super::super::vocabulary::outcomes::ControlDispatch,
    pub(in super::super) is_duplicate: bool,
}

pub(in super::super) struct NodeRunObservations {
    binding: crate::kernel::NodeRunBinding,
    active_run_ref: Option<String>,
    pub(in super::super) shutdown_observation: Option<crate::kernel::NodeRunShutdownObservation>,
    pub(in super::super) shutdown_receipt: Option<crate::kernel::NodeShutdownReceipt>,
}

impl NodeRunObservations {
    pub(in super::super) fn classify(
        &self,
        operation: &str,
        control_receipt: Option<&crate::kernel::ControlReceipt>,
        is_duplicate: bool,
    ) -> crate::kernel::NodeRunLifecycleOutcome {
        crate::kernel::classify_node_run_lifecycle(&crate::kernel::NodeRunLifecycleInput {
            operation,
            is_duplicate,
            current_run_ref: &self.binding.run_ref,
            current_startup_receipt_ref: &self.binding.startup_receipt_ref,
            active_run_ref: self.active_run_ref.as_deref(),
            shutdown_observation: self.shutdown_observation.as_ref(),
            shutdown_receipt: self.shutdown_receipt.as_ref(),
            control_receipt,
        })
    }

    pub(in super::super) fn run_ref(&self) -> &str {
        &self.binding.run_ref
    }
}

fn read_optional_node_artifact(
    root: &crate::node_state::DirectoryRoot,
    name: &str,
) -> crate::failures::Result<Option<preserves::IOValue>> {
    let path = super::super::store::storage::fixed_node_path(name)?;
    root.try_exists(&path)?
        .then(|| super::super::store::storage::read_preserves(root, &path))
        .transpose()
}

fn publish_and_import_node_file(
    root: &crate::node_state::DirectoryRoot,
    name: &str,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let path = super::super::store::storage::fixed_node_path(name)?;
    super::super::store::storage::publish_preserves(root, &path, value)?;
    super::super::store::storage::import_artifact(root, value)?;
    Ok(())
}

// r[impl molten.audit_f14.current_binding]
pub(in super::super) fn current_node_run_binding(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<crate::kernel::NodeRunBinding> {
    let value = super::super::store::storage::read_preserves(
        root,
        &super::super::store::storage::fixed_node_path(CURRENT_RUN_FILE)?,
    )?;
    let binding = crate::kernel::parse_node_run_binding(&value)?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &binding.state_root_ref,
        expected: &super::super::store::storage::state_root_profile_ref(root)?,
        label: "node run state root",
    })?;
    Ok(binding)
}

pub(in super::super) fn begin_node_run_binding(
    root: &crate::node_state::DirectoryRoot,
    startup_receipt_ref: &str,
) -> crate::failures::Result<crate::kernel::NodeRunBinding> {
    let previous = read_optional_node_artifact(root, CURRENT_RUN_FILE)?
        .as_ref()
        .map(crate::kernel::parse_node_run_binding)
        .transpose()?;
    let state_root_ref = super::super::store::storage::state_root_profile_ref(root)?;
    if let Some(previous) = &previous {
        super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
            actual: &previous.state_root_ref,
            expected: &state_root_ref,
            label: "previous node run state root",
        })?;
    }
    let value = crate::kernel::node_run_binding_value(&crate::kernel::NodeRunBindingValueInput {
        state_root_ref: &state_root_ref,
        startup_receipt_ref,
        previous_run_ref: previous.as_ref().map(|binding| binding.run_ref.as_str()),
    })?;
    let binding = crate::kernel::parse_node_run_binding(&value)?;
    publish_and_import_node_file(root, CURRENT_RUN_FILE, &value)?;
    for terminal in [CURRENT_RUN_SHUTDOWN_FILE, CURRENT_RUN_CLASSIFICATION_FILE] {
        let terminal_path = super::super::store::storage::fixed_node_path(terminal)?;
        if root.try_exists(&terminal_path)? {
            root.remove_regular_file(&terminal_path)?;
        }
    }
    debug_assert_eq!(binding.startup_receipt_ref, startup_receipt_ref);
    debug_assert!(!binding.run_ref.is_empty());
    Ok(binding)
}

pub(in super::super) fn active_lock_run_ref(
    value: &preserves::IOValue,
    binding: &crate::kernel::NodeRunBinding,
) -> crate::failures::Result<String> {
    let fields = value
        .collect_simple_record("node-control-lock-v2", Some(7))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-lock-v2 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_LOCK_SCHEMA_V2,
        crate::codec::FieldLabel("node control lock"),
    )?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &super::super::records::fields::record_string(&fields[1], "state-root")?,
        expected: &binding.state_root_ref,
        label: "node lock state root",
    })?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &super::super::records::fields::record_string(&fields[2], "startup")?,
        expected: &binding.startup_receipt_ref,
        label: "node lock startup",
    })?;
    let run_ref = super::super::records::fields::record_string(&fields[6], "run")?;
    super::super::records::guards::validate_ingress_ref(&run_ref, crate::codec::FieldLabel("node lock run ref"))?;
    debug_assert_eq!(fields.fields_iter().count(), 7);
    debug_assert!(!run_ref.is_empty());
    Ok(run_ref)
}

// r[impl molten.audit_f14.preserve_state]
pub(in super::super) fn read_node_run_observations(
    root: &crate::node_state::DirectoryRoot,
    startup_receipt_ref: &str,
) -> crate::failures::Result<NodeRunObservations> {
    let binding = current_node_run_binding(root)?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &binding.startup_receipt_ref,
        expected: startup_receipt_ref,
        label: "current node run startup",
    })?;
    let active_run_ref = read_optional_node_artifact(root, super::super::vocabulary::settings::CONTROL_LOCK_FILE)?
        .as_ref()
        .map(|value| active_lock_run_ref(value, &binding))
        .transpose()?;
    let shutdown_observation = read_optional_node_artifact(root, CURRENT_RUN_SHUTDOWN_FILE)?
        .as_ref()
        .map(crate::kernel::parse_node_run_shutdown_observation)
        .transpose()?;
    let shutdown_receipt = read_optional_node_artifact(root, super::super::vocabulary::settings::SHUTDOWN_FILE)?
        .as_ref()
        .map(crate::kernel::parse_node_shutdown_receipt)
        .transpose()?;
    debug_assert_eq!(binding.startup_receipt_ref, startup_receipt_ref);
    debug_assert!(!binding.run_ref.is_empty());
    Ok(NodeRunObservations {
        binding,
        active_run_ref,
        shutdown_observation,
        shutdown_receipt,
    })
}

pub(in super::super) fn completed_node_run_is_stopped(
    root: &crate::node_state::DirectoryRoot,
    startup_receipt_ref: &str,
) -> crate::failures::Result<bool> {
    let observations = read_node_run_observations(root, startup_receipt_ref)?;
    let control = completed_node_run_control(root, &observations)?;
    Ok(
        observations.classify("shutdown", control.as_ref(), false).lifecycle
            == crate::kernel::NodeRunLifecycle::Stopped,
    )
}

pub(in super::super) fn write_node_run_shutdown_observation(
    root: &crate::node_state::DirectoryRoot,
    input: &crate::kernel::NodeRunShutdownObservationValueInput<'_>,
) -> crate::failures::Result<()> {
    let value = crate::kernel::node_run_shutdown_observation_value(input)?;
    publish_and_import_node_file(root, CURRENT_RUN_SHUTDOWN_FILE, &value)
}

/// Records a receipted unclean-run classification as the interrupted run's terminal observation.
// r[impl molten.node.unclean_run_classification]
pub(in super::super) fn write_node_run_classification_observation(
    root: &crate::node_state::DirectoryRoot,
    classification_value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    publish_and_import_node_file(root, CURRENT_RUN_CLASSIFICATION_FILE, classification_value)
}

pub(in super::super) fn admit_current_run_shutdown_observations(
    root: &crate::node_state::DirectoryRoot,
    startup_receipt_ref: &str,
) -> crate::failures::Result<crate::kernel::NodeRunBinding> {
    let observations = read_node_run_observations(root, startup_receipt_ref)?;
    if observations.active_run_ref.as_deref() != Some(observations.binding.run_ref.as_str())
        || observations.shutdown_observation.is_some()
        || observations.shutdown_receipt.is_some()
    {
        return Err(crate::failures::Failure::invalid_harness(
            "node shutdown requires consistent current-run active observations",
        ));
    }
    Ok(observations.binding)
}

pub(in super::super) fn note_service_shutdown_observation(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
) {
    match completed_node_run_is_stopped(input.state_root, input.startup_receipt_ref) {
        Ok(true) => run.has_stopped = true,
        Ok(false) => run
            .diagnostics
            .push("node control service has unresolved current-run shutdown observations".to_string()),
        Err(error) => run.diagnostics.push(format!("node control service shutdown observation failed: {error}")),
    }
}

pub(in super::super) fn completed_node_run_control(
    root: &crate::node_state::DirectoryRoot,
    observations: &NodeRunObservations,
) -> crate::failures::Result<Option<crate::kernel::ControlReceipt>> {
    let Some(completion) = &observations.shutdown_observation else {
        return Ok(None);
    };
    let ledger = root.ledger_store()?;
    let value = crate::journal::read_artifact_with_root(&ledger, &completion.control_receipt_ref)?;
    crate::kernel::parse_control_receipt(&value).map(Some)
}

pub(in super::super) struct HeartbeatRefs<'a> {
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) lock_ref: &'a str,
}

pub(in super::super) fn write_control_loop_heartbeat(
    root: &crate::node_state::DirectoryRoot,
    refs: HeartbeatRefs<'_>,
) -> crate::failures::Result<(String, preserves::IOValue)> {
    let value = super::super::stamping::operations::heartbeat_receipt_value(
        &super::super::stamping::operations::HeartbeatReceiptValueInput {
            startup_receipt_ref: refs.startup_receipt_ref,
            lock_ref: refs.lock_ref,
            loop_sequence: 0,
            processed_count: 0,
            diagnostics: &[],
        },
    )?;
    let reference = crate::codec::canonical_hash(&value)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::paths::control_heartbeat_receipt_path(&reference)?,
        &value,
    )?;
    super::super::store::storage::import_artifact(root, &value)?;
    Ok((reference, value))
}

pub(in super::super) fn classify_control_dispatch_run(
    root: &crate::node_state::DirectoryRoot,
    binding: &crate::kernel::NodeRunBinding,
    observed: &ObservedControlDispatch,
) -> crate::failures::Result<crate::kernel::NodeRunLifecycle> {
    let dispatched = &observed.dispatch;
    let control = crate::kernel::parse_control_receipt(&dispatched.control_receipt_value)?;
    if dispatched.operation != "shutdown" || control.decision != "pass" {
        return Ok(crate::kernel::NodeRunLifecycle::Active);
    }
    let observations = read_node_run_observations(root, &binding.startup_receipt_ref)?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &observations.binding.run_ref,
        expected: &binding.run_ref,
        label: "control loop current run",
    })?;
    Ok(observations.classify(&dispatched.operation, Some(&control), observed.is_duplicate).lifecycle)
}
