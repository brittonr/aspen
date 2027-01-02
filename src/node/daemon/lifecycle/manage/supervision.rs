//! Supervisor policy encoding, parsing, import, and prior-run accounting.

pub fn control_supervisor_policy_value(
    input: &super::super::vocabulary::requests::ControlSupervisorPolicyInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_supervisor_policy_bounds(input.max_restarts, "max restarts")?;
    super::super::records::guards::validate_supervisor_policy_bounds(
        input.restart_window_ticks,
        "restart window ticks",
    )?;
    super::super::records::guards::validate_supervisor_policy_bounds(
        input.heartbeat_expiry_ticks,
        "heartbeat timeout ticks",
    )?;
    super::super::records::guards::validate_supervisor_policy_bounds(
        input.shutdown_drain_ticks,
        "shutdown drain ticks",
    )?;
    super::super::records::guards::validate_ingress_refs(input.policy_refs, "node control supervisor policy ref")?;
    super::super::records::guards::validate_ingress_refs(input.evidence_refs, "node control supervisor evidence ref")?;
    debug_assert!(input.restart_window_ticks > 0);
    debug_assert!(input.heartbeat_expiry_ticks > 0);
    Ok(crate::codec::record("node-control-supervisor-policy-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_SUPERVISOR_POLICY_SCHEMA),
        crate::codec::record("max-restarts", vec![crate::codec::string(input.max_restarts.to_string())]),
        crate::codec::record("restart-window-ticks", vec![crate::codec::string(
            input.restart_window_ticks.to_string(),
        )]),
        crate::codec::record("heartbeat-timeout-ticks", vec![crate::codec::string(
            input.heartbeat_expiry_ticks.to_string(),
        )]),
        crate::codec::record("shutdown-drain-ticks", vec![crate::codec::string(
            input.shutdown_drain_ticks.to_string(),
        )]),
        crate::codec::record("stale-lock-recovery", vec![crate::codec::string(if input.stale_lock_recovery {
            "allow"
        } else {
            "deny"
        })]),
        crate::codec::record("policy", vec![crate::codec::sequence(
            input.policy_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![crate::codec::string("bounded-restarts"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("bounded-heartbeat-timeout"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("explicit-stale-lock-policy"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("shutdown-drain-bound"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub fn parse_control_supervisor_policy(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlSupervisorPolicy> {
    let fields = value
        .collect_simple_record("node-control-supervisor-policy-v1", Some(9))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-supervisor-policy-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_SUPERVISOR_POLICY_SCHEMA,
        crate::codec::FieldLabel("node control supervisor policy"),
    )?;
    let has_stale_lock_recovery =
        match super::super::records::fields::record_string(&fields[5], "stale-lock-recovery")?.as_str() {
            "allow" => true,
            "deny" => false,
            other => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "node control supervisor stale lock recovery must be allow or deny, got {other}"
                )));
            }
        };
    let max_restarts = super::super::records::fields::record_u64_string(&fields[1], "max-restarts")?;
    let restart_window_ticks = super::super::records::fields::record_u64_string(&fields[2], "restart-window-ticks")?;
    let heartbeat_expiry_ticks =
        super::super::records::fields::record_u64_string(&fields[3], "heartbeat-timeout-ticks")?;
    let shutdown_drain_ticks = super::super::records::fields::record_u64_string(&fields[4], "shutdown-drain-ticks")?;
    super::super::records::guards::validate_supervisor_policy_bounds(max_restarts, "max restarts")?;
    super::super::records::guards::validate_supervisor_policy_bounds(restart_window_ticks, "restart window ticks")?;
    super::super::records::guards::validate_supervisor_policy_bounds(
        heartbeat_expiry_ticks,
        "heartbeat timeout ticks",
    )?;
    super::super::records::guards::validate_supervisor_policy_bounds(shutdown_drain_ticks, "shutdown drain ticks")?;
    debug_assert_eq!(fields.fields_iter().count(), 9);
    debug_assert!(restart_window_ticks > 0);
    Ok(super::super::vocabulary::outcomes::ControlSupervisorPolicy {
        policy_ref: crate::codec::canonical_hash(value)?,
        max_restarts,
        restart_window_ticks,
        heartbeat_expiry_ticks,
        shutdown_drain_ticks,
        stale_lock_recovery: has_stale_lock_recovery,
        policy_refs: super::super::records::fields::record_ref_strings(&fields[6], "policy")?,
        evidence_refs: super::super::records::fields::record_ref_strings(&fields[7], "evidence")?,
        value: value.clone(),
    })
}

pub fn import_control_supervisor_policy(
    state_root: &std::path::Path,
    policy_value: &preserves::IOValue,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlSupervisorPolicy> {
    super::super::store::storage::validate_state_root(state_root)?;
    let root = crate::node_state::DirectoryRoot::open(state_root)?;
    import_control_supervisor_policy_with_root(&root, policy_value)
}

pub fn import_control_supervisor_policy_with_root(
    root: &crate::node_state::DirectoryRoot,
    policy_value: &preserves::IOValue,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlSupervisorPolicy> {
    super::super::store::storage::ensure_state_layout(root)?;
    let policy = parse_control_supervisor_policy(policy_value)?;
    super::super::store::storage::import_artifact(root, policy_value)?;
    Ok(policy)
}

pub(in super::super) fn parse_control_supervisor_receipt(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlSupervisorReceipt> {
    let fields = value.collect_simple_record("node-control-supervisor-receipt-v1", Some(9)).ok_or_else(|| {
        crate::failures::Failure::invalid_harness("expected <node-control-supervisor-receipt-v1 ...>")
    })?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_SUPERVISOR_RECEIPT_SCHEMA,
        crate::codec::FieldLabel("node control supervisor receipt"),
    )?;
    Ok(super::super::vocabulary::outcomes::ControlSupervisorReceipt {
        receipt_ref: crate::codec::canonical_hash(value)?,
        decision: super::super::records::fields::record_string(&fields[1], "decision")?,
        operation: super::super::records::fields::record_string(&fields[2], "operation")?,
        supervisor_policy_ref: super::super::records::fields::record_optional_string(&fields[5], "policy")?,
        diagnostics: super::super::records::fields::record_strings(&fields[7], "diagnostics")?,
        value: value.clone(),
    })
}

fn service_run_supervisor_policy_ref(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    // The 18-field form inserts `tick-interval-ms` before the diagnostics; earlier fields keep
    // their positions.
    if let Some(fields) = value
        .collect_simple_record("node-control-service-run-receipt-v1", Some(18))
        .or_else(|| value.collect_simple_record("node-control-service-run-receipt-v1", Some(17)))
    {
        return super::super::records::fields::record_optional_string(&fields[13], "supervisor-policy");
    }
    Ok(None)
}

pub(in super::super) fn count_prior_supervised_service_runs(
    root: &crate::node_state::DirectoryRoot,
    supervisor_policy_ref: &str,
) -> crate::failures::Result<u64> {
    let service = root.control_service()?;
    let mut count = 0_u64;
    let mut checked = 0_u64;
    for entry in service.list_entries()? {
        if entry.kind != crate::node_state::EntryKind::RegularFile
            || !entry.name.ends_with(".service-run-receipt.preserves")
        {
            continue;
        }
        checked = checked.saturating_add(1);
        let bytes = service.read_entry(&entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
        let value = super::super::store::storage::decode_preserves(
            &format_args!("{}/{}", super::super::vocabulary::settings::CONTROL_SERVICE_DIR, entry.name),
            bytes,
        )?;
        if service_run_supervisor_policy_ref(&value)?.as_deref() == Some(supervisor_policy_ref) {
            count = count.checked_add(1).ok_or_else(|| {
                crate::failures::Failure::invalid_harness("node supervised service run count overflow")
            })?;
        }
    }
    debug_assert!(!supervisor_policy_ref.is_empty());
    debug_assert!(count <= checked);
    Ok(count)
}
