//! Canonical wire specs and port descriptors for the optional `onix.mesh.*` Continuity fabric
//! ports.

use alloc::string::ToString;

use super::super::*;
use super::*;

/// Returns the canonical wire specification for one of the four `onix.mesh.*` fabric ports.
// r[impl molten.fabric_transport.continuity_workspace_port_registry]
// r[impl molten.fabric_transport.continuity_workspace_workload_neutrality]
pub fn continuity_port_wire_spec(port_id: &str) -> Option<ContinuityPortWireSpec> {
    match port_id {
        CONTINUITY_DATASPACE_PORT_ID => Some(ContinuityPortWireSpec {
            port_id: CONTINUITY_DATASPACE_PORT_ID,
            alpn: IROH_MESH_POOL_ALPN,
            content_digest_domain: "molten.fabric.port.onix.mesh.continuity.dataspace.v1",
            ceilings: ContinuityFrameCeilings {
                max_frame_bytes: 65_536,
                max_depth: 16,
                max_nodes: 2_048,
                max_container_items: 256,
            },
            workload_neutral_non_claims: &CONTINUITY_WORKLOAD_NEUTRAL_NON_CLAIMS,
        }),
        MESH_DROP_PORT_ID => Some(ContinuityPortWireSpec {
            port_id: MESH_DROP_PORT_ID,
            alpn: IROH_MESH_POOL_ALPN,
            content_digest_domain: "molten.fabric.port.onix.mesh.drop.v1",
            ceilings: ContinuityFrameCeilings {
                max_frame_bytes: 262_144,
                max_depth: 16,
                max_nodes: 4_096,
                max_container_items: 512,
            },
            workload_neutral_non_claims: &CONTINUITY_WORKLOAD_NEUTRAL_NON_CLAIMS,
        }),
        MESH_LEASE_PORT_ID => Some(ContinuityPortWireSpec {
            port_id: MESH_LEASE_PORT_ID,
            alpn: IROH_MESH_POOL_ALPN,
            content_digest_domain: "molten.fabric.port.onix.mesh.lease.v1",
            ceilings: ContinuityFrameCeilings {
                max_frame_bytes: 32_768,
                max_depth: 12,
                max_nodes: 1_024,
                max_container_items: 128,
            },
            workload_neutral_non_claims: &CONTINUITY_WORKLOAD_NEUTRAL_NON_CLAIMS,
        }),
        MESH_LENS_PORT_ID => Some(ContinuityPortWireSpec {
            port_id: MESH_LENS_PORT_ID,
            alpn: IROH_MESH_POOL_ALPN,
            content_digest_domain: "molten.fabric.port.onix.mesh.lens.v1",
            ceilings: ContinuityFrameCeilings {
                max_frame_bytes: 65_536,
                max_depth: 16,
                max_nodes: 2_048,
                max_container_items: 256,
            },
            workload_neutral_non_claims: &CONTINUITY_WORKLOAD_NEUTRAL_NON_CLAIMS,
        }),
        _ => None,
    }
}

/// Returns the four canonical, optional, default-off (`enabled = false`) `onix.mesh.*` fabric port
/// descriptors bound to `conformance_ref` (a canonical lowercase `blake3:` digest).
// r[impl molten.fabric_transport.continuity_workspace_port_registry]
// r[impl molten.fabric_transport.continuity_workspace_workload_neutrality]
pub fn default_continuity_workspace_port_descriptors(conformance_ref: &str) -> alloc::vec::Vec<FabricPortDescriptor> {
    alloc::vec![
        dataspace_port_descriptor(conformance_ref, false),
        drop_port_descriptor(conformance_ref, false),
        lease_port_descriptor(conformance_ref, false),
        lens_port_descriptor(conformance_ref, false),
    ]
}

/// Builds a canonical `FabricPortRegistry` for the four `onix.mesh.*` ports where only ports
/// explicitly opted into by `policy` have `enabled = true`.
// r[impl molten.fabric_transport.continuity_workspace_port_registry]
// r[impl molten.fabric_transport.continuity_workspace_workload_neutrality]
pub fn build_continuity_port_registry(
    policy: &ContinuityHostPolicy,
    conformance_ref: &str,
) -> Result<FabricPortRegistry, alloc::vec::Vec<FabricPortIssue>> {
    let descriptors = alloc::vec![
        dataspace_port_descriptor(conformance_ref, policy.is_port_enabled(CONTINUITY_DATASPACE_PORT_ID)),
        drop_port_descriptor(conformance_ref, policy.is_port_enabled(MESH_DROP_PORT_ID)),
        lease_port_descriptor(conformance_ref, policy.is_port_enabled(MESH_LEASE_PORT_ID)),
        lens_port_descriptor(conformance_ref, policy.is_port_enabled(MESH_LENS_PORT_ID)),
    ];
    build_fabric_port_registry(&descriptors)
}

/// Constructs the exact canonical `FabricPortRequirement` matching one of the four `onix.mesh.*`
/// ports for system-extension admission checks.
pub fn continuity_port_requirement(port_id: &str) -> Option<FabricPortRequirement> {
    let descriptor = match port_id {
        CONTINUITY_DATASPACE_PORT_ID => dataspace_port_descriptor("", true),
        MESH_DROP_PORT_ID => drop_port_descriptor("", true),
        MESH_LEASE_PORT_ID => lease_port_descriptor("", true),
        MESH_LENS_PORT_ID => lens_port_descriptor("", true),
        _ => return None,
    };
    debug_assert_eq!(descriptor.port_id, port_id);
    debug_assert!(descriptor.enabled);
    Some(FabricPortRequirement {
        port_id: descriptor.port_id,
        version: descriptor.version,
        class: descriptor.class,
        operation_classes: descriptor.operation_classes,
        input_schema_refs: descriptor.input_schema_refs,
        output_schema_refs: descriptor.output_schema_refs,
        allowed_authorities: descriptor.authority_requirements,
        available_resources: descriptor.resource_requirements,
        expected_determinism: descriptor.determinism,
        expected_replay: descriptor.replay,
        expected_profile: descriptor.implementation_profile,
    })
}

fn dataspace_port_descriptor(conformance_ref: &str, is_enabled: bool) -> FabricPortDescriptor {
    FabricPortDescriptor {
        schema: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: CONTINUITY_DATASPACE_PORT_ID.to_string(),
        version: CONTINUITY_PORT_VERSION.to_string(),
        class: FabricPortClass::Transport,
        operation_classes: alloc::vec![
            "assert-continuity".to_string(),
            "observe-continuity".to_string(),
            "retract-continuity".to_string(),
            "sync-anti-entropy".to_string(),
        ],
        input_schema_refs: alloc::vec![
            CONTINUITY_ASSERTION_SCHEMA_REF.to_string(),
            CONTINUITY_SYNC_REQUEST_SCHEMA_REF.to_string(),
        ],
        output_schema_refs: alloc::vec![
            CONTINUITY_ASSERTION_SCHEMA_REF.to_string(),
            CONTINUITY_RETRACTION_RECEIPT_SCHEMA_REF.to_string(),
        ],
        authority_requirements: alloc::vec![
            crate::fabric::FabricAuthority::Transport,
            crate::fabric::FabricAuthority::ProtocolOwnership,
        ],
        resource_requirements: alloc::vec![
            FabricResource::Memory,
            FabricResource::NetworkBytes,
            FabricResource::Concurrency,
        ],
        determinism: DeterminismClass::DeterministicWithRecordedInputs,
        replay: ReplayClass::RecordedEffectRequired,
        implementation_profile: CONTINUITY_PORT_PROFILE.to_string(),
        conformance_refs: alloc::vec![conformance_ref.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: is_enabled,
    }
}

fn drop_port_descriptor(conformance_ref: &str, is_enabled: bool) -> FabricPortDescriptor {
    FabricPortDescriptor {
        schema: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: MESH_DROP_PORT_ID.to_string(),
        version: CONTINUITY_PORT_VERSION.to_string(),
        class: FabricPortClass::Transport,
        operation_classes: alloc::vec![
            "accept-drop".to_string(),
            "commit-drop-root".to_string(),
            "offer-drop".to_string(),
        ],
        input_schema_refs: alloc::vec![MESH_DROP_ENVELOPE_SCHEMA_REF.to_string()],
        output_schema_refs: alloc::vec![MESH_DROP_RECEIPT_SCHEMA_REF.to_string()],
        authority_requirements: alloc::vec![
            crate::fabric::FabricAuthority::Transport,
            crate::fabric::FabricAuthority::DurableState,
        ],
        resource_requirements: alloc::vec![
            FabricResource::StorageBytes,
            FabricResource::NetworkBytes,
            FabricResource::InputBytes,
            FabricResource::OutputBytes,
        ],
        determinism: DeterminismClass::ExternalEffect,
        replay: ReplayClass::RecordedEffectRequired,
        implementation_profile: CONTINUITY_PORT_PROFILE.to_string(),
        conformance_refs: alloc::vec![conformance_ref.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: is_enabled,
    }
}

fn lease_port_descriptor(conformance_ref: &str, is_enabled: bool) -> FabricPortDescriptor {
    FabricPortDescriptor {
        schema: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: MESH_LEASE_PORT_ID.to_string(),
        version: CONTINUITY_PORT_VERSION.to_string(),
        class: FabricPortClass::Authority,
        operation_classes: alloc::vec![
            "approve-lease".to_string(),
            "attenuate-lease".to_string(),
            "request-lease".to_string(),
            "revoke-lease".to_string(),
        ],
        input_schema_refs: alloc::vec![
            MESH_LEASE_REQUEST_SCHEMA_REF.to_string(),
            MESH_LEASE_REVOCATION_SCHEMA_REF.to_string(),
        ],
        output_schema_refs: alloc::vec![
            MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF.to_string(),
            MESH_LEASE_REVOCATION_RECEIPT_SCHEMA_REF.to_string(),
        ],
        authority_requirements: alloc::vec![
            crate::fabric::FabricAuthority::ProtocolOwnership,
            crate::fabric::FabricAuthority::Transport,
            crate::fabric::FabricAuthority::Policy,
        ],
        resource_requirements: alloc::vec![
            FabricResource::NetworkBytes,
            FabricResource::Concurrency,
            FabricResource::LogicalTime,
        ],
        determinism: DeterminismClass::DeterministicWithRecordedInputs,
        replay: ReplayClass::RecordedEffectRequired,
        implementation_profile: CONTINUITY_PORT_PROFILE.to_string(),
        conformance_refs: alloc::vec![conformance_ref.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: is_enabled,
    }
}

fn lens_port_descriptor(conformance_ref: &str, is_enabled: bool) -> FabricPortDescriptor {
    FabricPortDescriptor {
        schema: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: MESH_LENS_PORT_ID.to_string(),
        version: CONTINUITY_PORT_VERSION.to_string(),
        class: FabricPortClass::Transport,
        operation_classes: alloc::vec!["publish-index-assertion".to_string(), "query-lens".to_string()],
        input_schema_refs: alloc::vec![
            CONTINUITY_ASSERTION_SCHEMA_REF.to_string(),
            MESH_LENS_QUERY_SCHEMA_REF.to_string(),
        ],
        output_schema_refs: alloc::vec![MESH_LENS_RESULT_SCHEMA_REF.to_string()],
        authority_requirements: alloc::vec![
            crate::fabric::FabricAuthority::Transport,
            crate::fabric::FabricAuthority::ProtocolOwnership,
        ],
        resource_requirements: alloc::vec![
            FabricResource::Memory,
            FabricResource::NetworkBytes,
            FabricResource::QueueDepth,
        ],
        determinism: DeterminismClass::DeterministicWithRecordedInputs,
        replay: ReplayClass::RecordedEffectRequired,
        implementation_profile: CONTINUITY_PORT_PROFILE.to_string(),
        conformance_refs: alloc::vec![conformance_ref.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: is_enabled,
    }
}
