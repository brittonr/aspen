//! Durable schedule and slot-receipt canonical v2 envelope codecs.

use super::super::*;
use super::*;

/// Encodes a [`crate::durable_schedule::DurableScheduleV1`] into a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn encode_durable_schedule_envelope(
    schedule: &crate::durable_schedule::DurableScheduleV1,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    schedule.validate().map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid durable schedule: {error}"))
    })?;
    let payload = durable_schedule_to_iovalue(schedule);
    let scope = molten_preserves_shell::kamacite_v2::EnvelopeScope {
        schema_id: FABRIC_TIME_SCHEDULE_ENVELOPE_SCHEMA,
        domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
    };
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(scope, &payload)
}

/// Strictly decodes and validates a [`crate::durable_schedule::DurableScheduleV1`] from a
/// canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn decode_durable_schedule_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<(
    crate::durable_schedule::DurableScheduleV1,
    molten_preserves_shell::kamacite_v2::IoVeinEnvelope,
)> {
    let scope = molten_preserves_shell::kamacite_v2::EnvelopeScope {
        schema_id: FABRIC_TIME_SCHEDULE_ENVELOPE_SCHEMA,
        domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
    };
    let envelope = molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(bytes, scope)?;
    let schedule = durable_schedule_from_iovalue(&envelope.payload)?;
    schedule.validate().map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!(
            "decoded durable schedule failed validation: {error}"
        ))
    })?;
    Ok((schedule, envelope))
}

/// Encodes a [`crate::durable_schedule::CompletedSlotReceipt`] into a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn encode_completed_slot_receipt_envelope(
    receipt: &crate::durable_schedule::CompletedSlotReceipt,
) -> molten_node_host::error::Result<molten_preserves_shell::kamacite_v2::IoVeinEnvelope> {
    if let Some(reference) = receipt.receipt_ref.as_deref() {
        molten_preserves_shell::validate_content_ref(reference)?;
    }
    let payload = molten_preserves_shell::record("durable-schedule-slot-receipt-v1", vec![
        field("schedule-id", molten_preserves_shell::string(&receipt.schedule_id)),
        field("slot-epoch", molten_preserves_shell::u64_value(receipt.slot_epoch)),
        field("fence-term", molten_preserves_shell::u64_value(receipt.fence_term)),
        field("fence-index", molten_preserves_shell::u64_value(receipt.fence_index)),
        field("completed-by-node", molten_preserves_shell::string(&receipt.completed_by_node)),
        field("completed-at-tick", molten_preserves_shell::u64_value(receipt.completed_at_tick)),
        field("receipt-ref", optional_string(receipt.receipt_ref.as_deref())),
    ]);
    let scope = molten_preserves_shell::kamacite_v2::EnvelopeScope {
        schema_id: FABRIC_TIME_SLOT_RECEIPT_ENVELOPE_SCHEMA,
        domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
    };
    molten_preserves_shell::kamacite_v2::seal_iovalue_vein_envelope(scope, &payload)
}

/// Strictly decodes a [`crate::durable_schedule::CompletedSlotReceipt`] from a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn decode_completed_slot_receipt_envelope(
    bytes: &[u8],
) -> molten_node_host::error::Result<(
    crate::durable_schedule::CompletedSlotReceipt,
    molten_preserves_shell::kamacite_v2::IoVeinEnvelope,
)> {
    const RECEIPT_FIELD_COUNT: usize = 7;
    let scope = molten_preserves_shell::kamacite_v2::EnvelopeScope {
        schema_id: FABRIC_TIME_SLOT_RECEIPT_ENVELOPE_SCHEMA,
        domain_tag: FABRIC_TIME_ENVELOPE_DOMAIN,
    };
    let envelope = molten_preserves_shell::kamacite_v2::decode_iovalue_vein_envelope_for_schema(bytes, scope)?;
    let fields = envelope
        .payload
        .collect_simple_record("durable-schedule-slot-receipt-v1", Some(RECEIPT_FIELD_COUNT))
        .ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("expected durable-schedule-slot-receipt-v1")
        })?;
    let receipt_ref = decode_optional_string(&named_field_value(&fields[6], "receipt-ref")?, "receipt-ref")?;
    if let Some(reference) = receipt_ref.as_deref() {
        molten_preserves_shell::validate_content_ref(reference)?;
    }
    let receipt = crate::durable_schedule::CompletedSlotReceipt {
        schedule_id: record_string_field(&fields[0], "schedule-id")?,
        slot_epoch: record_u64_field(&fields[1], "slot-epoch")?,
        fence_term: record_u64_field(&fields[2], "fence-term")?,
        fence_index: record_u64_field(&fields[3], "fence-index")?,
        completed_by_node: record_string_field(&fields[4], "completed-by-node")?,
        completed_at_tick: record_u64_field(&fields[5], "completed-at-tick")?,
        receipt_ref,
    };
    Ok((receipt, envelope))
}

fn durable_schedule_to_iovalue(schedule: &crate::durable_schedule::DurableScheduleV1) -> preserves::IOValue {
    let cadence = match &schedule.cadence {
        crate::durable_schedule::ScheduleCadence::Interval {
            every_ticks,
            anchor_tick,
        } => molten_preserves_shell::record("interval", vec![
            molten_preserves_shell::u64_value(*every_ticks),
            molten_preserves_shell::u64_value(*anchor_tick),
        ]),
        crate::durable_schedule::ScheduleCadence::CalendarSlot {
            slot_width_ticks,
            cycle_slots,
            active_slots,
            epoch_anchor_ticks,
        } => molten_preserves_shell::record("calendar-slot", vec![
            molten_preserves_shell::u64_value(*slot_width_ticks),
            molten_preserves_shell::u64_value(*cycle_slots),
            molten_preserves_shell::sequence(
                active_slots.iter().copied().map(molten_preserves_shell::u64_value).collect(),
            ),
            molten_preserves_shell::u64_value(*epoch_anchor_ticks),
        ]),
    };
    let active_claim = match &schedule.active_claim {
        None => molten_preserves_shell::record("none", Vec::new()),
        Some(claim) => molten_preserves_shell::record("some", vec![molten_preserves_shell::record("claim", vec![
            molten_preserves_shell::string(&claim.schedule_id),
            molten_preserves_shell::u64_value(claim.slot_epoch),
            molten_preserves_shell::u64_value(claim.fence_term),
            molten_preserves_shell::u64_value(claim.fence_index),
            molten_preserves_shell::string(&claim.holder_node),
            molten_preserves_shell::u64_value(claim.claimed_at_tick),
            molten_preserves_shell::u64_value(claim.lease_until_tick),
            molten_preserves_shell::u64_value(claim.attempt),
        ])]),
    };
    molten_preserves_shell::record("durable-schedule-v1", vec![
        field("schema", molten_preserves_shell::string(&schedule.schema)),
        field("schedule-id", molten_preserves_shell::string(&schedule.schedule_id)),
        field("target-job", molten_preserves_shell::string(&schedule.target_job)),
        field("cadence", cadence),
        field("catch-up", molten_preserves_shell::string(schedule.catch_up.as_str())),
        field("lease-ttl-ticks", molten_preserves_shell::u64_value(schedule.lease_ttl_ticks)),
        field(
            "enabled",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(schedule.enabled)),
        ),
        field("next-due-tick", molten_preserves_shell::u64_value(schedule.next_due_tick)),
        field("last-completed-slot", optional_u64(schedule.last_completed_slot)),
        field("last-receipt-ref", optional_string(schedule.last_receipt_ref.as_deref())),
        field("active-claim", active_claim),
        field("pending-takeover-slot", optional_u64(schedule.pending_takeover_slot)),
        field("fence-term", molten_preserves_shell::u64_value(schedule.fence_term)),
        field("fence-index", molten_preserves_shell::u64_value(schedule.fence_index)),
        field("required-capabilities", strings_value(schedule.required_capabilities.iter().map(String::as_str))),
    ])
}

fn durable_schedule_from_iovalue(
    value: &preserves::IOValue,
) -> molten_node_host::error::Result<crate::durable_schedule::DurableScheduleV1> {
    const FIELD_COUNT: usize = 15;
    let fields = value
        .collect_simple_record("durable-schedule-v1", Some(FIELD_COUNT))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected durable-schedule-v1 record"))?;
    let cadence = decode_cadence(&named_field_value(&fields[3], "cadence")?)?;
    let catch_up = match record_string_field(&fields[4], "catch-up")?.as_str() {
        "skip-missed" => crate::durable_schedule::CatchUpPolicy::SkipMissed,
        "run-latest-once" => crate::durable_schedule::CatchUpPolicy::RunLatestOnce,
        other => {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "unsupported catch-up policy `{other}`"
            )));
        }
    };
    let required_capabilities = decode_string_set(&named_field_value(&fields[14], "required-capabilities")?)?;
    Ok(crate::durable_schedule::DurableScheduleV1 {
        schema: record_string_field(&fields[0], "schema")?,
        schedule_id: record_string_field(&fields[1], "schedule-id")?,
        target_job: record_string_field(&fields[2], "target-job")?,
        cadence,
        catch_up,
        lease_ttl_ticks: record_u64_field(&fields[5], "lease-ttl-ticks")?,
        enabled: record_bool_field(&fields[6], "enabled")?,
        next_due_tick: record_u64_field(&fields[7], "next-due-tick")?,
        last_completed_slot: decode_optional_u64(&named_field_value(&fields[8], "last-completed-slot")?)?,
        last_receipt_ref: decode_optional_string(
            &named_field_value(&fields[9], "last-receipt-ref")?,
            "last-receipt-ref",
        )?,
        active_claim: decode_optional_claim(&named_field_value(&fields[10], "active-claim")?)?,
        pending_takeover_slot: decode_optional_u64(&named_field_value(&fields[11], "pending-takeover-slot")?)?,
        fence_term: record_u64_field(&fields[12], "fence-term")?,
        fence_index: record_u64_field(&fields[13], "fence-index")?,
        required_capabilities,
    })
}

fn decode_cadence(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<crate::durable_schedule::ScheduleCadence> {
    if let Some(fields) = value.collect_simple_record("interval", Some(2)) {
        return Ok(crate::durable_schedule::ScheduleCadence::Interval {
            every_ticks: decode_u64(&fields[0], "every-ticks")?,
            anchor_tick: decode_u64(&fields[1], "anchor-tick")?,
        });
    }
    if let Some(fields) = value.collect_simple_record("calendar-slot", Some(4)) {
        let items = fields[2]
            .as_sequence()
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected active-slots sequence"))?;
        let mut active_slots = std::collections::BTreeSet::new();
        for item in items {
            active_slots.insert(decode_u64(&item, "active-slot")?);
        }
        return Ok(crate::durable_schedule::ScheduleCadence::CalendarSlot {
            slot_width_ticks: decode_u64(&fields[0], "slot-width-ticks")?,
            cycle_slots: decode_u64(&fields[1], "cycle-length-slots")?,
            active_slots,
            epoch_anchor_ticks: decode_u64(&fields[3], "epoch-offset-ticks")?,
        });
    }
    Err(molten_node_host::error::Failure::invalid_harness("unsupported durable schedule cadence record"))
}

fn decode_optional_claim(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<Option<crate::durable_schedule::ScheduleTriggerClaim>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let some_fields = value
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected optional active-claim"))?;
    let fields = some_fields[0]
        .collect_simple_record("claim", Some(8))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected claim record"))?;
    Ok(Some(crate::durable_schedule::ScheduleTriggerClaim {
        schedule_id: required_string(&fields[0], "claim.schedule-id")?,
        slot_epoch: decode_u64(&fields[1], "claim.slot-epoch")?,
        fence_term: decode_u64(&fields[2], "claim.fence-term")?,
        fence_index: decode_u64(&fields[3], "claim.fence-index")?,
        holder_node: required_string(&fields[4], "claim.holder-node")?,
        claimed_at_tick: decode_u64(&fields[5], "claim.claimed-at-tick")?,
        lease_until_tick: decode_u64(&fields[6], "claim.lease-until-tick")?,
        attempt: decode_u64(&fields[7], "claim.attempt")?,
    }))
}

fn decode_optional_u64(value: &preserves::Value<preserves::IOValue>) -> molten_node_host::error::Result<Option<u64>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let fields = value
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected optional u64"))?;
    decode_u64(&fields[0], "optional-u64").map(Some)
}

fn decode_optional_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<Option<String>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let fields = value
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected optional {label}")))?;
    required_string(&fields[0], label).map(Some)
}

fn decode_string_set(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<std::collections::BTreeSet<String>> {
    let items = value
        .as_sequence()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("expected string sequence"))?;
    let mut out = std::collections::BTreeSet::new();
    for item in items {
        out.insert(required_string(&item, "required-capability")?);
    }
    Ok(out)
}

fn decode_u64(value: &preserves::Value<preserves::IOValue>, label: &str) -> molten_node_host::error::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("u64 out of range for {label}: {error}"))
        })
}
