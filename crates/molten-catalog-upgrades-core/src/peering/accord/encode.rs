//! Canonical bootstrap input, handshake, agreement, and bootstrap receipt values.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::rules::*;
use super::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The agreement fields [`super::negotiate_peers`] settled on.
pub(super) struct AgreementValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) local: &'a HandshakeRecord,
    pub(super) remote: &'a HandshakeRecord,
    pub(super) selected_features: &'a FeatureVector,
    pub(super) admitted_joins: &'a [JoinRequest],
    pub(super) denied_joins: &'a [JoinRequest],
    pub(super) accepted_capabilities: &'a [CapabilityOffer],
    pub(super) resource_limits: &'a ResourceLimits,
}

/// A validated `peer-bootstrap-input-v1`: a peer hint that still requires join admission.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn bootstrap_input_value(input: &BootstrapInput) -> Result<PackedValue> {
    validate_bootstrap_input(input)?;
    Ok(record("peer-bootstrap-input-v1", vec![
        string(PEER_BOOTSTRAP_INPUT_SCHEMA),
        record("kind", vec![string(&input.kind)]),
        record("peer", vec![string(&input.peer)]),
        record("endpoint-id", vec![string(&input.endpoint_id)]),
        record("provenance", vec![string(&input.provenance_ref)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        checks_value(&[("bootstrap-input-is-hint", "pass"), ("join-admission-required", "pass")]),
    ]))
}

/// A validated `peer-handshake-v1`: identity, features, requested joins, capability offers, and
/// resource limits a node declares to a peer.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn handshake_value(input: &HandshakeValueInput<'_>) -> Result<PackedValue> {
    validate_handshake_input(input)?;
    Ok(record("peer-handshake-v1", vec![
        string(PEER_HANDSHAKE_SCHEMA),
        record("node", vec![
            record("id", vec![string(input.node_id)]),
            record("identity", vec![string(input.identity_ref)]),
            record("endpoint-id", vec![string(input.endpoint_id)]),
            record("version", vec![string(input.molten_version)]),
        ]),
        feature_vector_value(input.features),
        joins_field("requested-joins", input.requested_joins),
        record("capability-offers", vec![sequence(input.capability_offers.iter().map(offer_value).collect())]),
        resource_limits_value(input.resource_limits),
        record("policy", vec![refs_sequence(input.policy_refs)]),
        record("receipts", vec![refs_sequence(input.receipt_refs)]),
        checks_value(&[
            ("transport-identity-is-not-authority", "pass"),
            ("capability-offers-not-grants", "pass"),
            ("join-admission-required", "pass"),
            ("resource-limits-declared", "pass"),
        ]),
    ]))
}

/// The `peer-bootstrap-receipt-v1` of one bootstrap operation.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn bootstrap_receipt_value(input: &ReceiptValueInput<'_>) -> PackedValue {
    record("peer-bootstrap-receipt-v1", vec![
        string(PEER_BOOTSTRAP_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("handshakes", vec![
            record("local", vec![string(input.local_handshake_ref)]),
            record("remote", vec![string(input.remote_handshake_ref)]),
        ]),
        record("agreement", vec![optional_ref_value(input.agreement_ref)]),
        joins_field("admitted-joins", input.admitted_joins),
        joins_field("denied-joins", input.denied_joins),
        record("diagnostics", vec![refs_sequence(input.diagnostics)]),
        checks_value(&[
            ("no-transport-authority", "pass"),
            ("deterministic-feature-negotiation", "pass"),
            ("unsafe-downgrade-denied", "pass"),
            ("capability-offers-not-authority", "pass"),
            ("resource-limits-bound", "pass"),
        ]),
    ])
}

pub(super) fn agreement_value(input: &AgreementValueInput<'_>) -> PackedValue {
    record("peer-agreement-v1", vec![
        string(PEER_AGREEMENT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("peers", vec![peer_value("local", input.local), peer_value("remote", input.remote)]),
        feature_vector_value(input.selected_features),
        joins_field("admitted-joins", input.admitted_joins),
        joins_field("denied-joins", input.denied_joins),
        record("accepted-capabilities", vec![sequence(
            input.accepted_capabilities.iter().map(offer_value).collect(),
        )]),
        resource_limits_value(input.resource_limits),
        checks_value(&[
            ("join-admission", if input.denied_joins.is_empty() { "pass" } else { "fail" }),
            ("identity-not-authority", "pass"),
            ("remote-sync-join-policy", "pass"),
            ("topic-doc-protocol-job-joins-gated", "pass"),
            ("future-raft-joins-require-stronger-admission", "pass"),
        ]),
    ])
}

fn peer_value(label: &str, handshake: &HandshakeRecord) -> PackedValue {
    record(label, vec![string(&handshake.identity_ref), string(&handshake.endpoint_id)])
}

fn feature_vector_value(features: &FeatureVector) -> PackedValue {
    record("features", vec![
        record("runtime", vec![refs_sequence(&features.runtime_versions)]),
        record("registry", vec![refs_sequence(&features.registry_protocols)]),
        record("schema-identity", vec![refs_sequence(&features.schema_identities)]),
        record("preserves-boundary", vec![refs_sequence(&features.preserves_boundaries)]),
        record("handler-profiles", vec![refs_sequence(&features.handler_profiles)]),
        record("transports", vec![refs_sequence(&features.transports)]),
        record("replay", vec![string(if features.replay { "supported" } else { "unsupported" })]),
    ])
}

fn offer_value(offer: &CapabilityOffer) -> PackedValue {
    record("capability-offer", vec![
        record("capability", vec![string(&offer.capability)]),
        record("scope", vec![string(&offer.scope)]),
        record("attenuation", vec![string(&offer.attenuation)]),
        record("expires-at", vec![optional_u64_value(offer.expires_at)]),
        record("policy", vec![refs_sequence(&offer.policy_refs)]),
    ])
}

fn joins_field(label: &str, joins: &[JoinRequest]) -> PackedValue {
    record(label, vec![sequence(joins.iter().map(join_value).collect())])
}

fn join_value(join: &JoinRequest) -> PackedValue {
    record("join-request", vec![
        record("kind", vec![string(&join.kind)]),
        record("target", vec![string(&join.target)]),
        record("required-capability", vec![string(&join.required_capability)]),
    ])
}

fn resource_limits_value(limits: &ResourceLimits) -> PackedValue {
    record("resource-limits", vec![
        record("max-inflight", vec![u64_value(limits.max_inflight)]),
        record("max-bytes", vec![u64_value(limits.max_bytes)]),
        record("max-topics", vec![u64_value(limits.max_topics)]),
        record("max-jobs", vec![u64_value(limits.max_jobs)]),
    ])
}

fn optional_u64_value(value: Option<u64>) -> PackedValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![u64_value(value)]))
}
