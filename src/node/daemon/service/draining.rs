//! Service shutdown drain, finish, and lock removal.

pub(in super::super) fn note_shutdown_drain(
    input: super::super::ops::serving::ShutdownDrainInput<'_>,
) -> crate::failures::Result<super::super::ops::serving::ShutdownDrain> {
    let mut run = input.run;
    let mut supervisor_receipt_refs = input.supervisor_receipt_refs;
    if let Some(policy) = input.policy
        && run.has_stopped
    {
        let mut shutdown_diagnostics = Vec::new();
        if run.ticks > policy.shutdown_drain_ticks {
            let diagnostic = format!(
                "node control shutdown drain ticks {} exceeded supervisor bound {}",
                run.ticks, policy.shutdown_drain_ticks
            );
            run.diagnostics.push(diagnostic.clone());
            shutdown_diagnostics.push(diagnostic);
        }
        let receipt_ref = super::super::store::writers::write_supervisor_receipt(
            input.state_root,
            &super::super::stamping::services::SupervisorReceiptValueInput {
                decision: if shutdown_diagnostics.is_empty() {
                    "pass"
                } else {
                    "deny"
                },
                operation: "shutdown-drain",
                startup_receipt_ref: input.startup_receipt_ref,
                service_lock_ref: Some(input.service_lock_ref),
                supervisor_policy_ref: Some(&policy.policy_ref),
                topic: input.topic,
                diagnostics: &shutdown_diagnostics,
            },
        )?;
        supervisor_receipt_refs.push(receipt_ref);
    }
    debug_assert!(!input.startup_receipt_ref.is_empty());
    debug_assert!(!input.service_lock_ref.is_empty());
    Ok(super::super::ops::serving::ShutdownDrain {
        run,
        supervisor_receipt_refs,
    })
}

pub(in super::super) fn finish_service_run(
    input: super::super::ops::serving::FinishServiceInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlServe> {
    // An orderly stop at the stop marker is recorded as a diagnostic but is not a denial.
    let is_denied = input
        .run
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic != super::super::ops::ticking::STOP_MARKER_OBSERVED);
    let decision = if is_denied { "deny" } else { "pass" };
    let receipt_value = super::super::stamping::services::service_run_receipt_value(
        &super::super::stamping::services::ServiceRunReceiptValueInput {
            decision,
            startup_receipt_ref: input.startup_receipt_ref,
            service_lock_ref: Some(input.service_lock_ref),
            topic: input.topic,
            max_ticks: input.max_ticks,
            tick_interval_ms: input.tick_interval_ms,
            max_requests_per_tick: input.max_requests_per_tick,
            ticks: input.run.ticks,
            heartbeat_receipt_refs: &input.run.heartbeat_receipt_refs,
            ingress_receipt_refs: &input.run.ingress_receipt_refs,
            loop_receipt_refs: &input.run.loop_receipt_refs,
            processed_request_refs: &input.run.processed_request_refs,
            has_stopped: input.run.has_stopped,
            supervisor_policy_ref: input.supervisor_policy_ref,
            supervisor_receipt_refs: &input.supervisor_receipt_refs,
            diagnostics: &input.run.diagnostics,
        },
    )?;
    let service_receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    super::super::store::storage::publish_preserves(
        input.state_root,
        &super::super::store::paths::control_service_run_receipt_path(&service_receipt_ref)?,
        &receipt_value,
    )?;
    super::super::store::storage::import_artifact(input.state_root, &receipt_value)?;
    debug_assert!(!service_receipt_ref.is_empty());
    debug_assert_eq!(is_denied, decision == "deny");
    Ok(super::super::vocabulary::outcomes::ControlServe {
        service_receipt_ref,
        service_receipt_value: receipt_value,
        service_lock_ref: Some(input.service_lock_ref.to_string()),
        heartbeat_receipt_refs: input.run.heartbeat_receipt_refs,
        ingress_receipt_refs: input.run.ingress_receipt_refs,
        loop_receipt_refs: input.run.loop_receipt_refs,
        processed_request_refs: input.run.processed_request_refs,
        supervisor_policy_ref: input.supervisor_policy_ref.map(|value| value.to_string()),
        supervisor_receipt_refs: input.supervisor_receipt_refs,
        ticks: input.run.ticks,
        has_stopped: input.run.has_stopped,
        decision: decision.to_string(),
    })
}

pub(in super::super) fn denied_duplicate_service_run(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
    startup: &crate::kernel::NodeStartupReceipt,
    supervisor_policy: Option<&super::super::vocabulary::outcomes::ControlSupervisorPolicy>,
    inherited_supervisor_receipt_refs: &[String],
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlServe> {
    let lock_value = super::super::store::storage::read_preserves(
        state_root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?,
    )?;
    let service_lock_ref = crate::codec::canonical_hash(&lock_value)?;
    let diagnostics = vec!["node control service runner already active".to_string()];
    let mut supervisor_receipt_refs = inherited_supervisor_receipt_refs.to_vec();
    if let Some(policy) = supervisor_policy {
        let receipt_ref = super::super::store::writers::write_supervisor_receipt(
            state_root,
            &super::super::stamping::services::SupervisorReceiptValueInput {
                decision: "deny",
                operation: "duplicate-runner-deny",
                startup_receipt_ref: &startup.receipt_ref,
                service_lock_ref: Some(&service_lock_ref),
                supervisor_policy_ref: Some(&policy.policy_ref),
                topic: input.topic,
                diagnostics: &diagnostics,
            },
        )?;
        supervisor_receipt_refs.push(receipt_ref);
    }
    let receipt_value = super::super::stamping::services::service_run_receipt_value(
        &super::super::stamping::services::ServiceRunReceiptValueInput {
            decision: "deny",
            startup_receipt_ref: &startup.receipt_ref,
            service_lock_ref: Some(&service_lock_ref),
            topic: input.topic,
            max_ticks: input.max_ticks,
            tick_interval_ms: input.tick_interval_ms,
            max_requests_per_tick: input.max_requests_per_tick,
            ticks: 0,
            heartbeat_receipt_refs: &[],
            ingress_receipt_refs: &[],
            loop_receipt_refs: &[],
            processed_request_refs: &[],
            has_stopped: false,
            supervisor_policy_ref: supervisor_policy.map(|policy| policy.policy_ref.as_str()),
            supervisor_receipt_refs: &supervisor_receipt_refs,
            diagnostics: &diagnostics,
        },
    )?;
    let service_receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    super::super::store::storage::publish_preserves(
        state_root,
        &super::super::store::paths::control_service_run_receipt_path(&service_receipt_ref)?,
        &receipt_value,
    )?;
    super::super::store::storage::import_artifact(state_root, &receipt_value)?;
    debug_assert!(!service_receipt_ref.is_empty());
    debug_assert!(!service_lock_ref.is_empty());
    Ok(super::super::vocabulary::outcomes::ControlServe {
        service_receipt_ref,
        service_receipt_value: receipt_value,
        service_lock_ref: Some(service_lock_ref),
        heartbeat_receipt_refs: Vec::new(),
        ingress_receipt_refs: Vec::new(),
        loop_receipt_refs: Vec::new(),
        processed_request_refs: Vec::new(),
        supervisor_policy_ref: supervisor_policy.map(|policy| policy.policy_ref.clone()),
        supervisor_receipt_refs,
        ticks: 0,
        has_stopped: false,
        decision: "deny".to_string(),
    })
}

pub(in super::super) fn remove_service_lock(
    state_root: &crate::node_state::DirectoryRoot,
    service_lock_ref: &str,
) -> crate::failures::Result<()> {
    let path = crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    if !state_root.try_exists(&path)? {
        return Ok(());
    }
    let current_ref = crate::codec::canonical_hash(&super::super::store::storage::read_preserves(state_root, &path)?)?;
    if current_ref != service_lock_ref {
        return Err(crate::failures::Failure::invalid_harness("node control service lock changed during serve"));
    }
    state_root.remove_regular_file(&path)
}

pub(in super::super) fn ingress_receipt_decision(value: &preserves::IOValue) -> crate::failures::Result<String> {
    let fields = value
        .collect_simple_record("node-control-ingress-receipt-v1", Some(15))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-ingress-receipt-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_INGRESS_RECEIPT_SCHEMA,
        crate::codec::FieldLabel("node control ingress receipt"),
    )?;
    super::super::records::fields::record_string(&fields[1], "decision")
}
