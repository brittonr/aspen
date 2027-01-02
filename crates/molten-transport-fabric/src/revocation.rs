//! Canonical Preserves wire framing and enforcement receipts for the `<100 ms` priority
//! revocation lane on `molten/observe/1`.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]

/// Canonical schema tag for priority revocation directives traversing `molten/observe/1`.
pub const PRIORITY_REVOCATION_EVENT_SCHEMA: &str = "molten.observe.priority-revocation-event.v1";
/// Canonical schema tag for priority revocation enforcement receipts.
pub const PRIORITY_REVOCATION_RECEIPT_SCHEMA: &str = "molten.observe.priority-revocation-receipt.v1";
/// Maximum canonical packed Preserves wire bytes for one priority revocation directive.
pub const MAX_PRIORITY_REVOCATION_FRAME_BYTES: u64 = 16_384;

const PRIORITY_REVOCATION_RECORD_LABEL: &str = "priority-revocation-event-v1";
const PRIORITY_REVOCATION_EVENT_DOMAIN: &str = "molten.observe.priority-revocation-event.v1";
const PRIORITY_REVOCATION_RECEIPT_DOMAIN: &str = "molten.observe.priority-revocation-receipt.v1";

/// Typed fail-closed errors for priority revocation wire encoding/decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PriorityRevocationCodecError {
    MalformedPreserves,
    InvalidSchema,
    EmptyField(&'static str),
    InvalidAuthorityRef,
    InvalidRevocationEpoch,
    InvalidLeaseHorizon,
}

impl core::fmt::Display for PriorityRevocationCodecError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MalformedPreserves => {
                f.write_str("malformed or oversized canonical packed Preserves revocation frame")
            }
            Self::InvalidSchema => f.write_str("invalid priority revocation frame schema"),
            Self::EmptyField(field) => write!(f, "priority revocation frame field `{field}` must not be empty"),
            Self::InvalidAuthorityRef => {
                f.write_str("priority revocation frame authority_signature_ref must be a canonical blake3 ref")
            }
            Self::InvalidRevocationEpoch => f.write_str("priority revocation frame revocation_epoch must be positive"),
            Self::InvalidLeaseHorizon => f.write_str("original_lease_expires_at_tick must be >= issued_at_tick"),
        }
    }
}

impl core::error::Error for PriorityRevocationCodecError {}

/// Canonical Preserves receipt proving mid-stream revocation enforcement across `IrohPeerMesh`
/// (`molten/mesh-pool/2`) and `molten-dataspace-core::continuity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityRevocationEnforcementReceipt {
    pub event_ref: String,
    pub revocation_id: String,
    pub capability_id: String,
    pub fenced_endpoint_id: String,
    pub halted_stream_count: u64,
    pub retracted_assertion_refs: Vec<String>,
    pub observed_propagation_ms: u64,
    pub within_100ms_slo: bool,
    pub receipt_ref: String,
    pub value: preserves::IOValue,
}

/// Encode a [`PriorityRevocationDirective`] into strict canonical packed Preserves bytes along
/// with its domain-separated lowercase `blake3:` event digest.
///
/// # Errors
/// Returns exact [`PriorityRevocationCodecError`] variants on invalid fields.
// r[impl molten.authority.midstream_observe_revocation]
pub fn encode_priority_revocation_directive(
    directive: &molten_node_host::observability::PriorityRevocationDirective,
) -> Result<(Vec<u8>, String), PriorityRevocationCodecError> {
    validate_directive_fields(directive)?;
    let packed = molten_preserves_core::build::record(PRIORITY_REVOCATION_RECORD_LABEL, vec![
        molten_preserves_core::build::string(PRIORITY_REVOCATION_EVENT_SCHEMA),
        molten_preserves_core::build::string(&directive.revocation_id),
        molten_preserves_core::build::string(&directive.capability_id),
        molten_preserves_core::build::string(&directive.namespace_id),
        molten_preserves_core::build::string(&directive.origin_node),
        molten_preserves_core::build::string(&directive.owner_session),
        molten_preserves_core::build::string(&directive.target_endpoint_id),
        molten_preserves_core::build::u64_value(directive.revocation_epoch),
        molten_preserves_core::build::string(&directive.revoked_by_node),
        molten_preserves_core::build::string(&directive.reason),
        molten_preserves_core::build::u64_value(directive.issued_at_tick),
        molten_preserves_core::build::u64_value(directive.original_lease_expires_at_tick),
        molten_preserves_core::build::string(&directive.authority_signature_ref),
    ]);
    let bytes = molten_preserves_core::writer::encode_canonical(&packed);
    let event_ref = molten_preserves_core::identity::domain_ref(PRIORITY_REVOCATION_EVENT_DOMAIN, &bytes).into_string();
    debug_assert!(!bytes.is_empty());
    debug_assert!(directive.revocation_epoch > 0);
    Ok((bytes, event_ref))
}

/// Decode a strict canonical packed Preserves [`PriorityRevocationDirective`] from `bytes` and
/// return `(directive, event_ref)`.
///
/// # Errors
/// Returns exact [`PriorityRevocationCodecError`] variants on malformed bytes or invalid fields.
// r[impl molten.authority.midstream_observe_revocation]
pub fn decode_priority_revocation_directive(
    bytes: &[u8],
) -> Result<(molten_node_host::observability::PriorityRevocationDirective, String), PriorityRevocationCodecError> {
    let limits = molten_preserves_core::reader::DecodeLimits {
        max_bytes: MAX_PRIORITY_REVOCATION_FRAME_BYTES,
        max_depth: 8,
        max_nodes: 128,
        max_container_items: 32,
    };
    let value = molten_preserves_core::reader::decode_canonical(bytes, &limits)
        .map_err(|_| PriorityRevocationCodecError::MalformedPreserves)?;
    let molten_preserves_core::model::PackedValue::Record(rec) = value else {
        return Err(PriorityRevocationCodecError::MalformedPreserves);
    };
    let molten_preserves_core::model::PackedValue::Symbol(sym) = rec.label.as_ref() else {
        return Err(PriorityRevocationCodecError::MalformedPreserves);
    };
    let fields = &rec.fields;
    if sym != PRIORITY_REVOCATION_RECORD_LABEL || fields.len() != 13 {
        return Err(PriorityRevocationCodecError::MalformedPreserves);
    }
    let schema = expect_string(&fields[0])?;
    if schema != PRIORITY_REVOCATION_EVENT_SCHEMA {
        return Err(PriorityRevocationCodecError::InvalidSchema);
    }
    let directive = molten_node_host::observability::PriorityRevocationDirective {
        revocation_id: expect_string(&fields[1])?,
        capability_id: expect_string(&fields[2])?,
        namespace_id: expect_string(&fields[3])?,
        origin_node: expect_string(&fields[4])?,
        owner_session: expect_string(&fields[5])?,
        target_endpoint_id: expect_string(&fields[6])?,
        revocation_epoch: expect_u64(&fields[7])?,
        revoked_by_node: expect_string(&fields[8])?,
        reason: expect_string(&fields[9])?,
        issued_at_tick: expect_u64(&fields[10])?,
        original_lease_expires_at_tick: expect_u64(&fields[11])?,
        authority_signature_ref: expect_string(&fields[12])?,
    };
    validate_directive_fields(&directive)?;
    let event_ref = molten_preserves_core::identity::domain_ref(PRIORITY_REVOCATION_EVENT_DOMAIN, bytes).into_string();
    debug_assert_eq!(schema, PRIORITY_REVOCATION_EVENT_SCHEMA);
    debug_assert!(!event_ref.is_empty());
    Ok((directive, event_ref))
}

/// Measured enforcement counters for a [`PriorityRevocationEnforcementReceipt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnforcementMetrics {
    pub halted_stream_count: u64,
    pub observed_propagation_ms: u64,
}

/// Build a canonical Preserves [`PriorityRevocationEnforcementReceipt`] binding revocation event
/// digest, halted stream count, retracted Continuity assertions, and measured `<100 ms` latency.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]
#[must_use]
pub fn build_priority_revocation_receipt(
    event_ref: &str,
    directive: &molten_node_host::observability::PriorityRevocationDirective,
    mut retracted_assertion_refs: Vec<String>,
    metrics: EnforcementMetrics,
) -> PriorityRevocationEnforcementReceipt {
    let EnforcementMetrics {
        halted_stream_count,
        observed_propagation_ms,
    } = metrics;
    retracted_assertion_refs.sort();
    retracted_assertion_refs.dedup();
    let is_within_100ms_slo = observed_propagation_ms < molten_node_host::observability::PRIORITY_REVOCATION_SLO_MS;
    let retracted_seq: Vec<preserves::IOValue> =
        retracted_assertion_refs.iter().map(molten_preserves_shell::string).collect();
    let value = molten_preserves_shell::record("priority-revocation-receipt-v1", vec![
        molten_preserves_shell::string(PRIORITY_REVOCATION_RECEIPT_SCHEMA),
        kv("event-ref", molten_preserves_shell::string(event_ref)),
        kv("revocation-id", molten_preserves_shell::string(&directive.revocation_id)),
        kv("capability-id", molten_preserves_shell::string(&directive.capability_id)),
        kv("fenced-endpoint-id", molten_preserves_shell::string(&directive.target_endpoint_id)),
        kv("halted-stream-count", molten_preserves_shell::u64_value(halted_stream_count)),
        kv("retracted-assertions", molten_preserves_shell::sequence(retracted_seq)),
        kv("observed-propagation-ms", molten_preserves_shell::u64_value(observed_propagation_ms)),
        kv("within-100ms-slo", preserves::IOValue::new(is_within_100ms_slo)),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| {
        molten_preserves_core::identity::domain_ref(
            PRIORITY_REVOCATION_RECEIPT_DOMAIN,
            directive.revocation_id.as_bytes(),
        )
        .into_string()
    });
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(retracted_assertion_refs.windows(2).all(|pair| pair[0] < pair[1]));
    PriorityRevocationEnforcementReceipt {
        event_ref: event_ref.to_owned(),
        revocation_id: directive.revocation_id.clone(),
        capability_id: directive.capability_id.clone(),
        fenced_endpoint_id: directive.target_endpoint_id.clone(),
        halted_stream_count,
        retracted_assertion_refs,
        observed_propagation_ms,
        within_100ms_slo: is_within_100ms_slo,
        receipt_ref,
        value,
    }
}

fn validate_directive_fields(
    directive: &molten_node_host::observability::PriorityRevocationDirective,
) -> Result<(), PriorityRevocationCodecError> {
    for (field, value) in [
        ("revocation_id", directive.revocation_id.as_str()),
        ("capability_id", directive.capability_id.as_str()),
        ("namespace_id", directive.namespace_id.as_str()),
        ("origin_node", directive.origin_node.as_str()),
        ("owner_session", directive.owner_session.as_str()),
        ("revoked_by_node", directive.revoked_by_node.as_str()),
        ("reason", directive.reason.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(PriorityRevocationCodecError::EmptyField(field));
        }
    }
    if directive.revocation_epoch == 0 {
        return Err(PriorityRevocationCodecError::InvalidRevocationEpoch);
    }
    if directive.original_lease_expires_at_tick < directive.issued_at_tick {
        return Err(PriorityRevocationCodecError::InvalidLeaseHorizon);
    }
    if !molten_core::protocol_oracle::is_content_ref(&directive.authority_signature_ref) {
        return Err(PriorityRevocationCodecError::InvalidAuthorityRef);
    }
    debug_assert!(directive.revocation_epoch > 0);
    debug_assert!(directive.original_lease_expires_at_tick >= directive.issued_at_tick);
    Ok(())
}

fn kv(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}

fn expect_string(value: &molten_preserves_core::model::PackedValue) -> Result<String, PriorityRevocationCodecError> {
    value.as_str().map(str::to_owned).ok_or(PriorityRevocationCodecError::MalformedPreserves)
}

fn expect_u64(value: &molten_preserves_core::model::PackedValue) -> Result<u64, PriorityRevocationCodecError> {
    let molten_preserves_core::model::PackedValue::SignedInteger(raw) = value else {
        return Err(PriorityRevocationCodecError::MalformedPreserves);
    };
    raw.to_u64().ok_or(PriorityRevocationCodecError::MalformedPreserves)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIG_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn priority_revocation_directive_roundtrips_and_rejects_corrupted_bytes() {
        let directive = molten_node_host::observability::PriorityRevocationDirective {
            revocation_id: String::from("rev-001"),
            capability_id: String::from("cap-drop-lease-1"),
            namespace_id: String::from("continuity.personal.user-1"),
            origin_node: String::from("node-alpha"),
            owner_session: String::from("sess-1"),
            target_endpoint_id: String::from("iroh:peer-alpha"),
            revocation_epoch: 2,
            revoked_by_node: String::from("authority-root"),
            reason: String::from("operator-revoked-lease"),
            issued_at_tick: 100,
            original_lease_expires_at_tick: 1_000,
            authority_signature_ref: SIG_REF.to_owned(),
        };
        let (bytes, event_ref) = encode_priority_revocation_directive(&directive).expect("encode revocation");
        let (decoded, decoded_ref) = decode_priority_revocation_directive(&bytes).expect("decode revocation");
        assert_eq!(decoded, directive);
        assert_eq!(decoded_ref, event_ref);

        let receipt =
            build_priority_revocation_receipt(&event_ref, &decoded, vec![SIG_REF.to_owned()], EnforcementMetrics {
                halted_stream_count: 2,
                observed_propagation_ms: 7,
            });
        assert!(receipt.within_100ms_slo);
        assert_eq!(receipt.halted_stream_count, 2);

        let bad_err = decode_priority_revocation_directive(b"not-valid-preserves")
            .expect_err("corrupted revocation bytes must fail closed");
        assert_eq!(bad_err, PriorityRevocationCodecError::MalformedPreserves);
    }
}
