//! `peer-handshake-v1` parsing.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::rules::*;
use super::scan::*;
use super::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Parses a peer handshake, requiring its transport-identity and capability-offer checks to pass.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_handshake(value: &PackedValue) -> Result<HandshakeRecord> {
    let fields = record_fields(value, "peer-handshake-v1", 9, || "expected <peer-handshake-v1 ...>".to_string())?;
    require_schema(
        &fields[0],
        PEER_HANDSHAKE_SCHEMA,
        molten_preserves_core::view::FieldLabel("peer handshake schema"),
    )?;
    let node_fields = record_fields(&fields[1], "node", 4, || "peer handshake missing node field".to_string())?;
    let features = parse_feature_vector(&fields[2])?;
    let requested_joins = parse_join_sequence(&fields[3], "requested-joins")?;
    let capability_offers = parse_offer_sequence(&fields[4], "capability-offers")?;
    let resource_limits = parse_resource_limits(&fields[5])?;
    let policy_refs = parse_ref_sequence(&fields[6], "policy")?;
    let receipt_refs = parse_ref_sequence(&fields[7], "receipts")?;
    let checks = parse_checks(&fields[8])?;
    require_check(&checks, "transport-identity-is-not-authority")?;
    require_check(&checks, "capability-offers-not-grants")?;
    debug_assert_eq!(fields.len(), 9);
    debug_assert_eq!(node_fields.len(), 4);
    Ok(HandshakeRecord {
        handshake_ref: canonical_hash(value),
        node_id: record_string(&node_fields[0], "id")?,
        identity_ref: record_string(&node_fields[1], "identity")?,
        endpoint_id: record_string(&node_fields[2], "endpoint-id")?,
        molten_version: record_string(&node_fields[3], "version")?,
        features,
        requested_joins,
        capability_offers,
        resource_limits,
        policy_refs,
        receipt_refs,
        value: value.clone(),
    })
}

fn parse_feature_vector(value: &PackedValue) -> Result<FeatureVector> {
    let fields = record_fields(value, "features", 7, || "expected peer features".to_string())?;
    Ok(FeatureVector {
        runtime_versions: parse_string_sequence(&fields[0], "runtime")?,
        registry_protocols: parse_string_sequence(&fields[1], "registry")?,
        schema_identities: parse_string_sequence(&fields[2], "schema-identity")?,
        preserves_boundaries: parse_string_sequence(&fields[3], "preserves-boundary")?,
        handler_profiles: parse_string_sequence(&fields[4], "handler-profiles")?,
        transports: parse_string_sequence(&fields[5], "transports")?,
        replay: record_string(&fields[6], "replay")? == "supported",
    })
}

fn parse_offer(value: &PackedValue) -> Result<CapabilityOffer> {
    let fields = record_fields(value, "capability-offer", 5, || "expected capability offer".to_string())?;
    let offer = CapabilityOffer {
        capability: record_string(&fields[0], "capability")?,
        scope: record_string(&fields[1], "scope")?,
        attenuation: record_string(&fields[2], "attenuation")?,
        expires_at: parse_optional_u64(&fields[3], "expires-at")?,
        policy_refs: parse_ref_sequence(&fields[4], "policy")?,
    };
    validate_offer(&offer)?;
    Ok(offer)
}

fn parse_offer_sequence(value: &PackedValue, label: &str) -> Result<Vec<CapabilityOffer>> {
    field_sequence(value, label)?.iter().map(parse_offer).collect()
}

fn parse_join(value: &PackedValue) -> Result<JoinRequest> {
    let fields = record_fields(value, "join-request", 3, || "expected join request".to_string())?;
    let join = JoinRequest {
        kind: record_string(&fields[0], "kind")?,
        target: record_string(&fields[1], "target")?,
        required_capability: record_string(&fields[2], "required-capability")?,
    };
    validate_join(&join)?;
    Ok(join)
}

fn parse_join_sequence(value: &PackedValue, label: &str) -> Result<Vec<JoinRequest>> {
    field_sequence(value, label)?.iter().map(parse_join).collect()
}

fn parse_resource_limits(value: &PackedValue) -> Result<ResourceLimits> {
    let fields = record_fields(value, "resource-limits", 4, || "expected resource limits".to_string())?;
    Ok(ResourceLimits {
        max_inflight: record_u64(&fields[0], "max-inflight")?,
        max_bytes: record_u64(&fields[1], "max-bytes")?,
        max_topics: record_u64(&fields[2], "max-topics")?,
        max_jobs: record_u64(&fields[3], "max-jobs")?,
    })
}
