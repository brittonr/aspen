//! Canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope` framing and fail-closed
//! envelope-verified GC coordination for `molten mantle-coord`.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
// r[impl molten.preserves.mantle_coord_and_rising_tide_envelopes]

use super::pack::*;
use super::*;

mod model {
    use super::*;

    /// Domain separation tag for all `mantle-coord` Kamacite Preserves v2 envelopes.
    pub const MANTLE_COORD_ENVELOPE_DOMAIN: &str = "aspen.mantle-coord.envelope.v2";

    /// Inputs for fail-closed envelope-verified Mantle GC plan evaluation.
    pub struct MantleGcEnvelopeRequest<'a> {
        pub plan_envelope_bytes: &'a [u8],
        pub lease_envelope_bytes: &'a [&'a [u8]],
        pub flake_replay_index_envelope_bytes: Option<&'a [u8]>,
        /// Minimum monotonic generation fence required for admission; any plan with
        /// `generation_fence < required_min_fence` is denied fail-closed as stale.
        pub required_min_fence: u64,
        pub candidate_roots: &'a [alloc::string::String],
        pub protected_paths: &'a [alloc::string::String],
    }

    /// Verified Mantle GC coordination receipt binding the canonical Preserves v2 digests of the
    /// evaluated plan, active leases, optional Flake-Replay index, and emitted decision envelope.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MantleGcEnvelopeReceipt {
        pub decision: GcSafetyDecision,
        pub decision_envelope: molten_preserves_core::kamacite_v2::VeinEnvelope,
        pub plan_envelope_digest: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
        pub lease_envelope_digests: alloc::vec::Vec<molten_preserves_core::kamacite_v2::CanonicalBlake3Hex>,
        pub flake_replay_index_digest: Option<molten_preserves_core::kamacite_v2::CanonicalBlake3Hex>,
    }
}

pub use self::eval::*;
pub use self::model::*;

const fn envelope_scope(schema_id: &str) -> molten_preserves_core::kamacite_v2::EnvelopeScope<'_> {
    molten_preserves_core::kamacite_v2::EnvelopeScope {
        schema_id,
        domain_tag: MANTLE_COORD_ENVELOPE_DOMAIN,
    }
}

/// Encodes a validated [`MantleGcLease`] into a canonical `vein_envelope`.
pub fn encode_gc_lease_envelope(
    lease: &MantleGcLease,
) -> Result<molten_preserves_core::kamacite_v2::VeinEnvelope, MantleCoordError> {
    lease.validate()?;
    Ok(molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        envelope_scope(MANTLE_GC_LEASE_SCHEMA),
        gc_lease_to_packed(lease),
    )?)
}

/// Strictly decodes and validates a [`MantleGcLease`] from a canonical `vein_envelope`.
pub fn decode_gc_lease_envelope(
    bytes: &[u8],
) -> Result<(MantleGcLease, molten_preserves_core::kamacite_v2::VeinEnvelope), MantleCoordError> {
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        bytes,
        envelope_scope(MANTLE_GC_LEASE_SCHEMA),
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )?;
    let lease = gc_lease_from_packed(envelope.payload())?;
    Ok((lease, envelope))
}

/// Encodes a [`MantleGcPlan`] into a canonical `vein_envelope` after validating its lowercase
/// 64-hex `plan_digest_blake3`.
pub fn encode_gc_plan_envelope(
    plan: &MantleGcPlan,
) -> Result<molten_preserves_core::kamacite_v2::VeinEnvelope, MantleCoordError> {
    validate_blake3_hex(&plan.plan_digest_blake3, molten_preserves_core::view::FieldLabel("plan_digest_blake3"))?;
    Ok(molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        envelope_scope(MANTLE_GC_PLAN_SCHEMA),
        gc_plan_to_packed(plan),
    )?)
}

/// Strictly decodes a [`MantleGcPlan`] from a canonical `vein_envelope`, validating its canonical
/// lowercase 64-hex `plan_digest_blake3`.
pub fn decode_gc_plan_envelope(
    bytes: &[u8],
) -> Result<(MantleGcPlan, molten_preserves_core::kamacite_v2::VeinEnvelope), MantleCoordError> {
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        bytes,
        envelope_scope(MANTLE_GC_PLAN_SCHEMA),
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )?;
    let plan = gc_plan_from_packed(envelope.payload())?;
    validate_blake3_hex(&plan.plan_digest_blake3, molten_preserves_core::view::FieldLabel("plan_digest_blake3"))?;
    Ok((plan, envelope))
}

/// Encodes a validated [`FlakeReplayRecord`] into a canonical `vein_envelope`.
pub fn encode_flake_replay_record_envelope(
    record: &FlakeReplayRecord,
) -> Result<molten_preserves_core::kamacite_v2::VeinEnvelope, MantleCoordError> {
    record.validate()?;
    Ok(molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        envelope_scope(record.schema.as_str()),
        flake_replay_record_to_packed(record),
    )?)
}

/// Encodes a validated canonical Kamacite [`KamaciteFlakeReplayRecord`] into a canonical
/// `vein_envelope`, guaranteeing bit-identical wire bytes with
/// [`encode_flake_replay_record_envelope`].
pub fn encode_kamacite_flake_replay_record_envelope(
    record: &KamaciteFlakeReplayRecord,
) -> Result<molten_preserves_core::kamacite_v2::VeinEnvelope, MantleCoordError> {
    let projected = FlakeReplayRecord::from(record);
    encode_flake_replay_record_envelope(&projected)
}

/// Strictly decodes and validates a [`FlakeReplayRecord`] from a canonical `vein_envelope`.
pub fn decode_flake_replay_record_envelope(
    bytes: &[u8],
) -> Result<(FlakeReplayRecord, molten_preserves_core::kamacite_v2::VeinEnvelope), MantleCoordError> {
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical(
        bytes,
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )?;
    if envelope.domain_tag() != MANTLE_COORD_ENVELOPE_DOMAIN {
        return Err(MantleCoordError::Envelope(
            molten_preserves_core::kamacite_v2::VeinEnvelopeError::DomainMismatch {
                expected: alloc::string::String::from(MANTLE_COORD_ENVELOPE_DOMAIN),
                actual: alloc::string::String::from(envelope.domain_tag()),
            },
        ));
    }
    if !ALLOWED_FLAKE_REPLAY_SCHEMAS.contains(&envelope.schema_id()) {
        return Err(MantleCoordError::InvalidSchema {
            expected: "aspen.mantle.flake-replay-index-entry.v1 or mantle.debug-snapshot.v1",
            actual: alloc::string::String::from(envelope.schema_id()),
        });
    }
    let record = flake_replay_record_from_packed(envelope.payload())?;
    if record.schema != envelope.schema_id() {
        return Err(MantleCoordError::InvalidSchema {
            expected: "matching envelope schema_id",
            actual: record.schema,
        });
    }
    debug_assert_eq!(envelope.domain_tag(), MANTLE_COORD_ENVELOPE_DOMAIN);
    debug_assert_eq!(record.schema, envelope.schema_id());
    Ok((record, envelope))
}

/// Strictly decodes and validates a canonical Kamacite [`KamaciteFlakeReplayRecord`] from a
/// canonical `vein_envelope`.
pub fn decode_kamacite_flake_replay_record_envelope(
    bytes: &[u8],
) -> Result<(KamaciteFlakeReplayRecord, molten_preserves_core::kamacite_v2::VeinEnvelope), MantleCoordError> {
    let (record, envelope) = decode_flake_replay_record_envelope(bytes)?;
    let kamacite = record.to_kamacite()?;
    Ok((kamacite, envelope))
}

/// Encodes a [`FlakeReplayIndex`] into a canonical `vein_envelope`.
pub fn encode_flake_replay_index_envelope(
    index: &FlakeReplayIndex,
) -> Result<molten_preserves_core::kamacite_v2::VeinEnvelope, MantleCoordError> {
    for record in index.records.values() {
        record.validate()?;
    }
    Ok(molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        envelope_scope(FLAKE_REPLAY_INDEX_SCHEMA),
        flake_replay_index_to_packed(index),
    )?)
}

mod eval {
    use super::*;

    /// Strictly decodes and validates a [`FlakeReplayIndex`] from a canonical `vein_envelope`.
    pub fn decode_flake_replay_index_envelope(
        bytes: &[u8],
    ) -> Result<(FlakeReplayIndex, molten_preserves_core::kamacite_v2::VeinEnvelope), MantleCoordError> {
        let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
            bytes,
            envelope_scope(FLAKE_REPLAY_INDEX_SCHEMA),
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )?;
        let index = flake_replay_index_from_packed(envelope.payload())?;
        Ok((index, envelope))
    }

    /// Strictly decodes a sealed [`MantleGcEnvelopeReceipt`] from its canonical `vein_envelope`
    /// bytes.
    pub fn decode_gc_receipt_envelope(bytes: &[u8]) -> Result<MantleGcEnvelopeReceipt, MantleCoordError> {
        let decision_envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
            bytes,
            envelope_scope(MANTLE_GC_DECISION_SCHEMA),
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )?;
        let (decision, plan_hex, lease_hexes, replay_hex) = gc_decision_from_packed(decision_envelope.payload())?;
        let plan_envelope_digest = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(&plan_hex)
            .map_err(|_| MantleCoordError::MalformedEnvelopePayload("invalid plan_envelope_digest"))?;
        let mut lease_envelope_digests = alloc::vec::Vec::with_capacity(lease_hexes.len());
        for hex in &lease_hexes {
            lease_envelope_digests.push(
                molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(hex)
                    .map_err(|_| MantleCoordError::MalformedEnvelopePayload("invalid lease_envelope_digest"))?,
            );
        }
        let flake_replay_index_digest = match replay_hex {
            None => None,
            Some(hex) => Some(
                molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(&hex)
                    .map_err(|_| MantleCoordError::MalformedEnvelopePayload("invalid flake_replay_index_digest"))?,
            ),
        };
        debug_assert_eq!(lease_envelope_digests.len(), lease_hexes.len());
        debug_assert_eq!(decision_envelope.schema_id(), MANTLE_GC_DECISION_SCHEMA);
        Ok(MantleGcEnvelopeReceipt {
            decision,
            decision_envelope,
            plan_envelope_digest,
            lease_envelope_digests,
            flake_replay_index_digest,
        })
    }

    /// Verifies canonical `kamacite-preserves-packed-canonical-v2` envelopes for the GC plan,
    /// active leases, and optional Flake-Replay index, checks monotonic fence progression
    /// against `required_min_fence`, evaluates GC safety, and seals a digest-bound canonical GC
    /// receipt.
    pub fn evaluate_gc_plan_envelope_safety(
        request: &MantleGcEnvelopeRequest<'_>,
    ) -> Result<MantleGcEnvelopeReceipt, MantleCoordError> {
        let (plan, plan_envelope) = decode_gc_plan_envelope(request.plan_envelope_bytes)?;
        if plan.generation_fence < request.required_min_fence {
            return Err(MantleCoordError::StaleGenerationFence {
                host: plan.host,
                submitted_fence: plan.generation_fence,
                required_min_fence: request.required_min_fence,
            });
        }

        let mut leases = alloc::vec::Vec::with_capacity(request.lease_envelope_bytes.len());
        let mut lease_digests = alloc::vec::Vec::with_capacity(request.lease_envelope_bytes.len());
        for lease_bytes in request.lease_envelope_bytes {
            let (lease, lease_env) = decode_gc_lease_envelope(lease_bytes)?;
            leases.push(lease);
            lease_digests.push(lease_env.envelope_digest().clone());
        }

        let flake_replay_index_digest = match request.flake_replay_index_envelope_bytes {
            None => None,
            Some(bytes) => {
                let (_index, index_env) = decode_flake_replay_index_envelope(bytes)?;
                Some(index_env.envelope_digest().clone())
            }
        };

        let decision = evaluate_gc_plan_safety(&plan, &leases, request.candidate_roots, request.protected_paths);
        let lease_hex_strings: alloc::vec::Vec<alloc::string::String> =
            lease_digests.iter().map(|d| alloc::string::String::from(d.as_hex())).collect();
        let decision_payload = gc_decision_to_packed(
            &decision,
            plan_envelope.envelope_digest().as_hex(),
            &lease_hex_strings,
            flake_replay_index_digest
                .as_ref()
                .map(molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::as_hex),
        );
        let decision_envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
            envelope_scope(MANTLE_GC_DECISION_SCHEMA),
            decision_payload,
        )?;
        debug_assert!(plan.generation_fence >= request.required_min_fence);
        debug_assert_eq!(leases.len(), lease_digests.len());
        Ok(MantleGcEnvelopeReceipt {
            decision,
            decision_envelope,
            plan_envelope_digest: plan_envelope.envelope_digest().clone(),
            lease_envelope_digests: lease_digests,
            flake_replay_index_digest,
        })
    }
}
