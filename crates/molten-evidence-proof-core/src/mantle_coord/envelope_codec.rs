//! Pure `#![no_std]` canonical `PackedValue` codecs for Mantle GC coordination records and
//! Flake-Replay indexes.
// r[impl molten.preserves.mantle_coord_and_rising_tide_envelopes]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use molten_preserves_core::model::PackedValue;

use super::*;

pub(super) fn gc_lease_to_packed(lease: &MantleGcLease) -> PackedValue {
    PackedValue::symbol_record("mantle-gc-lease-v1", vec![
        PackedValue::string(&lease.schema),
        PackedValue::string(&lease.lease_id),
        PackedValue::string(&lease.host),
        strings_seq(&lease.pinned_store_paths),
        PackedValue::from(lease.created_at_ms),
        PackedValue::from(lease.expires_at_ms),
    ])
}

pub(super) fn gc_lease_from_packed(value: &PackedValue) -> Result<MantleGcLease, MantleCoordError> {
    let fields = value
        .symbol_record_fields("mantle-gc-lease-v1", 6)
        .ok_or(MantleCoordError::MalformedEnvelopePayload("expected mantle-gc-lease-v1"))?;
    let lease = MantleGcLease {
        schema: req_str(&fields[0], "lease.schema")?,
        lease_id: req_str(&fields[1], "lease.lease_id")?,
        host: req_str(&fields[2], "lease.host")?,
        pinned_store_paths: req_str_seq(&fields[3], "lease.pinned_store_paths")?,
        created_at_ms: req_u64(&fields[4], "lease.created_at_ms")?,
        expires_at_ms: req_u64(&fields[5], "lease.expires_at_ms")?,
    };
    lease.validate()?;
    Ok(lease)
}

pub(super) fn gc_plan_to_packed(plan: &MantleGcPlan) -> PackedValue {
    PackedValue::symbol_record("mantle-gc-plan-v1", vec![
        PackedValue::string(&plan.host),
        PackedValue::string(&plan.store_dir),
        PackedValue::string(&plan.plan_digest_blake3),
        strings_seq(&plan.evict_paths),
        PackedValue::from(plan.generation_fence),
        PackedValue::from(plan.fabric_time_ms),
        opt_str(plan.override_reason.as_deref()),
        strings_seq(&plan.non_claims),
    ])
}

pub(super) fn gc_plan_from_packed(value: &PackedValue) -> Result<MantleGcPlan, MantleCoordError> {
    let fields = value
        .symbol_record_fields("mantle-gc-plan-v1", 8)
        .ok_or(MantleCoordError::MalformedEnvelopePayload("expected mantle-gc-plan-v1"))?;
    Ok(MantleGcPlan {
        host: req_str(&fields[0], "plan.host")?,
        store_dir: req_str(&fields[1], "plan.store_dir")?,
        plan_digest_blake3: req_str(&fields[2], "plan.plan_digest_blake3")?,
        evict_paths: req_str_seq(&fields[3], "plan.evict_paths")?,
        generation_fence: req_u64(&fields[4], "plan.generation_fence")?,
        fabric_time_ms: req_u64(&fields[5], "plan.fabric_time_ms")?,
        override_reason: req_opt_str(&fields[6], "plan.override_reason")?,
        non_claims: req_str_seq(&fields[7], "plan.non_claims")?,
    })
}

pub(super) fn gc_decision_to_packed(
    decision: &GcSafetyDecision,
    plan_envelope_digest: &str,
    lease_envelope_digests: &[String],
    flake_replay_index_digest: Option<&str>,
) -> PackedValue {
    let decision_value = match decision {
        GcSafetyDecision::Allow {
            schema,
            host,
            store_dir,
            plan_digest_blake3,
            generation_fence,
            fabric_time_ms,
            evict_paths,
            decision_digest_blake3,
            active_lease_ids,
            non_claims,
        } => PackedValue::symbol_record("allow", vec![
            PackedValue::string(schema),
            PackedValue::string(host),
            PackedValue::string(store_dir),
            PackedValue::string(plan_digest_blake3),
            PackedValue::from(*generation_fence),
            PackedValue::from(*fabric_time_ms),
            strings_seq(evict_paths),
            PackedValue::string(decision_digest_blake3),
            strings_seq(active_lease_ids),
            strings_seq(non_claims),
        ]),
        GcSafetyDecision::Deny {
            schema,
            host,
            plan_digest_blake3,
            fabric_time_ms,
            conflicting_paths,
            blocking_lease_ids,
            reason,
        } => PackedValue::symbol_record("deny", vec![
            PackedValue::string(schema),
            PackedValue::string(host),
            PackedValue::string(plan_digest_blake3),
            PackedValue::from(*fabric_time_ms),
            strings_seq(conflicting_paths),
            strings_seq(blocking_lease_ids),
            PackedValue::string(reason),
        ]),
    };
    PackedValue::symbol_record("mantle-gc-receipt-v1", vec![
        decision_value,
        PackedValue::string(plan_envelope_digest),
        strings_seq(lease_envelope_digests),
        opt_str(flake_replay_index_digest),
    ])
}

pub(super) fn gc_decision_from_packed(
    value: &PackedValue,
) -> Result<(GcSafetyDecision, String, Vec<String>, Option<String>), MantleCoordError> {
    let outer = value
        .symbol_record_fields("mantle-gc-receipt-v1", 4)
        .ok_or(MantleCoordError::MalformedEnvelopePayload("expected mantle-gc-receipt-v1"))?;
    let decision = decode_gc_decision_inner(&outer[0])?;
    let plan_envelope_digest = req_str(&outer[1], "receipt.plan_envelope_digest")?;
    let lease_envelope_digests = req_str_seq(&outer[2], "receipt.lease_envelope_digests")?;
    let flake_replay_index_digest = req_opt_str(&outer[3], "receipt.flake_replay_index_digest")?;
    Ok((decision, plan_envelope_digest, lease_envelope_digests, flake_replay_index_digest))
}

fn decode_gc_decision_inner(value: &PackedValue) -> Result<GcSafetyDecision, MantleCoordError> {
    if let Some(fields) = value.symbol_record_fields("allow", 10) {
        return Ok(GcSafetyDecision::Allow {
            schema: req_str(&fields[0], "allow.schema")?,
            host: req_str(&fields[1], "allow.host")?,
            store_dir: req_str(&fields[2], "allow.store_dir")?,
            plan_digest_blake3: req_str(&fields[3], "allow.plan_digest_blake3")?,
            generation_fence: req_u64(&fields[4], "allow.generation_fence")?,
            fabric_time_ms: req_u64(&fields[5], "allow.fabric_time_ms")?,
            evict_paths: req_str_seq(&fields[6], "allow.evict_paths")?,
            decision_digest_blake3: req_str(&fields[7], "allow.decision_digest_blake3")?,
            active_lease_ids: req_str_seq(&fields[8], "allow.active_lease_ids")?,
            non_claims: req_str_seq(&fields[9], "allow.non_claims")?,
        });
    }
    if let Some(fields) = value.symbol_record_fields("deny", 7) {
        return Ok(GcSafetyDecision::Deny {
            schema: req_str(&fields[0], "deny.schema")?,
            host: req_str(&fields[1], "deny.host")?,
            plan_digest_blake3: req_str(&fields[2], "deny.plan_digest_blake3")?,
            fabric_time_ms: req_u64(&fields[3], "deny.fabric_time_ms")?,
            conflicting_paths: req_str_seq(&fields[4], "deny.conflicting_paths")?,
            blocking_lease_ids: req_str_seq(&fields[5], "deny.blocking_lease_ids")?,
            reason: req_str(&fields[6], "deny.reason")?,
        });
    }
    Err(MantleCoordError::MalformedEnvelopePayload("expected allow or deny decision record"))
}

pub(super) fn flake_replay_record_to_packed(record: &FlakeReplayRecord) -> PackedValue {
    PackedValue::symbol_record("flake-replay-record-v1", vec![
        PackedValue::string(&record.replay_id),
        PackedValue::string(&record.schema),
        PackedValue::string(&record.host),
        PackedValue::string(&record.repo),
        PackedValue::string(&record.rev),
        PackedValue::string(&record.target),
        PackedValue::string(&record.bundle_blake3),
        PackedValue::string(&record.iroh_blob_ticket),
        PackedValue::from(record.fabric_time_ms),
        strings_seq(&record.non_claims),
    ])
}

pub(super) fn flake_replay_record_from_packed(value: &PackedValue) -> Result<FlakeReplayRecord, MantleCoordError> {
    let fields = value
        .symbol_record_fields("flake-replay-record-v1", 10)
        .ok_or(MantleCoordError::MalformedEnvelopePayload("expected flake-replay-record-v1"))?;
    let record = FlakeReplayRecord {
        replay_id: req_str(&fields[0], "record.replay_id")?,
        schema: req_str(&fields[1], "record.schema")?,
        host: req_str(&fields[2], "record.host")?,
        repo: req_str(&fields[3], "record.repo")?,
        rev: req_str(&fields[4], "record.rev")?,
        target: req_str(&fields[5], "record.target")?,
        bundle_blake3: req_str(&fields[6], "record.bundle_blake3")?,
        iroh_blob_ticket: req_str(&fields[7], "record.iroh_blob_ticket")?,
        fabric_time_ms: req_u64(&fields[8], "record.fabric_time_ms")?,
        non_claims: req_str_seq(&fields[9], "record.non_claims")?,
    };
    record.validate()?;
    Ok(record)
}

pub(super) fn flake_replay_index_to_packed(index: &FlakeReplayIndex) -> PackedValue {
    let records = index.records.values().map(flake_replay_record_to_packed).collect();
    PackedValue::symbol_record("flake-replay-index-v1", vec![
        PackedValue::string(&index.schema),
        PackedValue::Sequence(records),
    ])
}

pub(super) fn flake_replay_index_from_packed(value: &PackedValue) -> Result<FlakeReplayIndex, MantleCoordError> {
    let fields = value
        .symbol_record_fields("flake-replay-index-v1", 2)
        .ok_or(MantleCoordError::MalformedEnvelopePayload("expected flake-replay-index-v1"))?;
    let schema = req_str(&fields[0], "index.schema")?;
    if schema != FLAKE_REPLAY_INDEX_SCHEMA {
        return Err(MantleCoordError::InvalidSchema {
            expected: FLAKE_REPLAY_INDEX_SCHEMA,
            actual: schema,
        });
    }
    let PackedValue::Sequence(items) = &fields[1] else {
        return Err(MantleCoordError::MalformedEnvelopePayload("index.records must be a sequence"));
    };
    let mut records = Vec::with_capacity(items.len());
    for item in items {
        records.push(flake_replay_record_from_packed(item)?);
    }
    FlakeReplayIndex::from_records(records)
}

fn strings_seq(values: &[String]) -> PackedValue {
    PackedValue::Sequence(values.iter().map(|s| PackedValue::string(s)).collect())
}

fn opt_str(value: Option<&str>) -> PackedValue {
    match value {
        None => PackedValue::symbol_record("none", Vec::new()),
        Some(text) => PackedValue::symbol_record("some", vec![PackedValue::string(text)]),
    }
}

fn req_str(value: &PackedValue, label: &'static str) -> Result<String, MantleCoordError> {
    value.as_str().map(String::from).ok_or(MantleCoordError::MalformedEnvelopePayload(label))
}

fn req_u64(value: &PackedValue, label: &'static str) -> Result<u64, MantleCoordError> {
    match value {
        PackedValue::SignedInteger(integer) => integer
            .to_i128()
            .and_then(|num| u64::try_from(num).ok())
            .ok_or(MantleCoordError::MalformedEnvelopePayload(label)),
        _ => Err(MantleCoordError::MalformedEnvelopePayload(label)),
    }
}

fn req_str_seq(value: &PackedValue, label: &'static str) -> Result<Vec<String>, MantleCoordError> {
    let PackedValue::Sequence(items) = value else {
        return Err(MantleCoordError::MalformedEnvelopePayload(label));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(req_str(item, label)?);
    }
    Ok(out)
}

fn req_opt_str(value: &PackedValue, label: &'static str) -> Result<Option<String>, MantleCoordError> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let fields = value.symbol_record_fields("some", 1).ok_or(MantleCoordError::MalformedEnvelopePayload(label))?;
    req_str(&fields[0], label).map(Some)
}
