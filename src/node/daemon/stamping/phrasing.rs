//! Receipt summaries for supervisors, control, and current runs.

pub(in super::super) fn supervisor_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    if let Ok(policy) = super::super::lifecycle::supervision::parse_control_supervisor_policy(value) {
        debug_assert!(!policy.policy_ref.is_empty());
        return Ok(Some(format!(
            "node control supervisor policy ref={} restarts={} stale_lock_recovery={}",
            policy.policy_ref, policy.max_restarts, policy.stale_lock_recovery
        )));
    }
    if let Ok(receipt) = super::super::lifecycle::supervision::parse_control_supervisor_receipt(value) {
        debug_assert!(!receipt.decision.is_empty());
        return Ok(Some(format!(
            "node control supervisor decision={} operation={} policy={}",
            receipt.decision,
            receipt.operation,
            receipt.supervisor_policy_ref.unwrap_or_else(|| "none".to_string())
        )));
    }
    if let Some(fields) = value.collect_simple_record("node-control-service-run-receipt-v1", Some(18)) {
        return Ok(Some(format!(
            "node control service run decision={} ticks={} tick_interval_ms={} heartbeats={} stopped={}",
            super::super::records::fields::record_string(&fields[1], "decision")?,
            super::super::records::fields::record_string(&fields[7], "ticks")?,
            super::super::records::fields::record_string(&fields[15], "tick-interval-ms")?,
            super::super::records::fields::record_sequence_len(&fields[8], "heartbeats")?,
            super::super::records::fields::record_string(&fields[12], "stopped")?
        )));
    }
    if let Some(fields) = value
        .collect_simple_record("node-control-service-run-receipt-v1", Some(17))
        .or_else(|| value.collect_simple_record("node-control-service-run-receipt-v1", Some(15)))
    {
        return Ok(Some(format!(
            "node control service run decision={} ticks={} heartbeats={} stopped={}",
            super::super::records::fields::record_string(&fields[1], "decision")?,
            super::super::records::fields::record_string(&fields[7], "ticks")?,
            super::super::records::fields::record_sequence_len(&fields[8], "heartbeats")?,
            super::super::records::fields::record_string(&fields[12], "stopped")?
        )));
    }
    Ok(None)
}

pub(in super::super) fn control_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    if let Some(fields) = value.collect_simple_record("node-control-queue-receipt-v1", Some(9)) {
        debug_assert_eq!(fields.fields_iter().count(), 9);
        return Ok(Some(format!(
            "node control queue decision={} phase={} request={}",
            super::super::records::fields::record_string(&fields[1], "decision")?,
            super::super::records::fields::record_string(&fields[2], "phase")?,
            super::super::records::fields::record_string(&fields[4], "request")?
        )));
    }
    if let Some(fields) = value.collect_simple_record("node-control-operation-receipt-v1", Some(8)) {
        debug_assert_eq!(fields.fields_iter().count(), 8);
        return Ok(Some(format!(
            "node control operation decision={} operation={} request={}",
            super::super::records::fields::record_string(&fields[1], "decision")?,
            super::super::records::fields::record_string(&fields[2], "operation")?,
            super::super::records::fields::record_string(&fields[3], "request")?
        )));
    }
    if let Some(fields) = value.collect_simple_record("node-control-heartbeat-receipt-v1", Some(9)) {
        return Ok(Some(format!(
            "node control heartbeat decision={} startup={} processed={}",
            super::super::records::fields::record_string(&fields[1], "decision")?,
            super::super::records::fields::record_string(&fields[2], "startup")?,
            super::super::records::fields::record_string(&fields[5], "processed-count")?
        )));
    }
    if let Some(fields) = value.collect_simple_record("node-control-loop-receipt-v1", Some(11)) {
        return Ok(Some(format!(
            "node control loop decision={} startup={} processed={} stopped={}",
            super::super::records::fields::record_string(&fields[1], "decision")?,
            super::super::records::fields::record_string(&fields[2], "startup")?,
            super::super::records::fields::record_sequence_len(&fields[5], "processed-requests")?,
            super::super::records::fields::record_string(&fields[7], "stopped")?
        )));
    }
    Ok(None)
}

pub(in super::super) fn run_state_summary(value: &preserves::IOValue) -> crate::failures::Result<Option<String>> {
    if let Some(fields) = value.collect_simple_record("node-control-lock-v2", Some(7)) {
        debug_assert_eq!(fields.fields_iter().count(), 7);
        super::super::records::guards::require_schema(
            &fields[0],
            crate::codec::NODE_CONTROL_LOCK_SCHEMA_V2,
            crate::codec::FieldLabel("node control lock"),
        )?;
        return Ok(Some(format!(
            "node control lock startup={} owner={} run={}",
            super::super::records::fields::record_string(&fields[2], "startup")?,
            super::super::records::fields::record_string(&fields[3], "owner")?,
            super::super::records::fields::record_string(&fields[6], "run")?
        )));
    }
    if let Ok(binding) = crate::kernel::parse_node_run_binding(value) {
        debug_assert!(!binding.run_ref.is_empty());
        return Ok(Some(format!(
            "node control run binding run={} startup={}",
            binding.run_ref, binding.startup_receipt_ref
        )));
    }
    if let Ok(observation) = crate::kernel::parse_node_run_shutdown_observation(value) {
        return Ok(Some(format!(
            "node control run shutdown observation run={} startup={} shutdown={}",
            observation.run_ref, observation.startup_receipt_ref, observation.shutdown_receipt_ref
        )));
    }
    Ok(None)
}
