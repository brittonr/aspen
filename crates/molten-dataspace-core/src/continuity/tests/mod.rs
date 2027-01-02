use super::*;

mod basic;
mod lifecycle;
mod security;

pub(super) const NS_PERSONAL: &str = "continuity.personal.alice";
pub(super) const NS_WORK: &str = "continuity.workspace.team";
pub(super) const AUTHORITY_NODE: &str = "aspen-authority";

pub(super) struct PackedRecordSpec<'a> {
    pub(super) label: &'a str,
    pub(super) payload: &'a str,
}

pub(super) fn packed_record(spec: PackedRecordSpec<'_>) -> Vec<u8> {
    molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::record(spec.label, vec![
        molten_preserves_core::build::string(spec.payload),
    ]))
}

pub(super) fn record_pattern(label: &str) -> Vec<u8> {
    let pattern = crate::predicates::RuntimePattern::record(label, vec![crate::predicates::RecordPatternEntry {
        position: 0,
        pattern: Box::new(crate::predicates::RuntimePattern::wildcard("payload")),
    }]);
    molten_preserves_core::writer::encode_canonical(&pattern.to_value())
}

pub(super) fn setup_replica() -> ContinuityReplica {
    let mut replica = ContinuityReplica::new();
    replica
        .admit_namespace(
            ContinuityNamespaceDescriptor::standard(StandardNamespaceInput {
                namespace_id: NS_PERSONAL,
                owning_extension: "onix-mesh-ext",
                active_generation: 1,
                capability_scope: "cap.continuity.personal",
                max_lease_ttl_ticks: 600,
            })
            .with_authority_node(AUTHORITY_NODE),
        )
        .expect("admit personal namespace");
    replica
        .admit_namespace(
            ContinuityNamespaceDescriptor::standard(StandardNamespaceInput {
                namespace_id: NS_WORK,
                owning_extension: "onix-mesh-ext",
                active_generation: 1,
                capability_scope: "cap.continuity.work",
                max_lease_ttl_ticks: 600,
            })
            .with_authority_node(AUTHORITY_NODE),
        )
        .expect("admit work namespace");
    for (node, session, cap) in [
        ("tile-desktop", "sess-tile", "cap-tile"),
        ("rats-terminal", "sess-rats", "cap-rats"),
        ("rex-android", "sess-rex", "cap-rex"),
        ("onix-darwin", "sess-darwin", "cap-darwin"),
    ] {
        replica
            .admit_peer_grant(ContinuityPeerGrant::standard(node, session, NS_PERSONAL, cap, 5_000), 1)
            .expect("admit peer grant");
    }
    assert_eq!(replica.logical_tick(), 1);
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
    replica
}

pub(super) fn peer_envelope(
    namespace_id: &str,
    peer: (&str, &str, &str),
    lease: (u64, u64, u64),
    packed_bytes: Vec<u8>,
) -> ContinuityAssertionEnvelope {
    ContinuityAssertionEnvelope {
        namespace_id: namespace_id.to_string(),
        schema_ref: CONTINUITY_ASSERTION_SCHEMA_REF.to_string(),
        origin_node: peer.0.to_string(),
        owner_session: peer.1.to_string(),
        service_generation: lease.0,
        lease_epoch: lease.1,
        lease_expires_tick: lease.2,
        capability_id: peer.2.to_string(),
        packed_bytes,
    }
}
