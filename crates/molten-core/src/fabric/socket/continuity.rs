//! Optional, default-off Continuity and Workspace system-extension fabric ports (`#![no_std]`).
//!
//! Defines the four `onix.mesh.*` `molten.fabric.port-descriptor.v1` entries, their `IrohPeerMesh`
//! (`molten/mesh-pool/2`) wire ceilings, host opt-in policy, and active-generation fail-closed
//! port router while keeping `molten-core` strictly free of UI, Wayland, or desktop semantics.

#[path = "continuity/catalog.rs"]
mod catalog;

pub use catalog::*;

use super::*;

mod ports {
    /// Multiplexed `IrohPeerMesh` ALPN carrying all four optional `onix.mesh.*` fabric ports.
    pub const IROH_MESH_POOL_ALPN: &str = "molten/mesh-pool/2";
    /// Reviewed implementation profile name for multiplexed `IrohPeerMesh` Continuity ports.
    pub const CONTINUITY_PORT_PROFILE: &str = "iroh-mesh-pool-v2";
    /// Exact descriptor version required for all four initial Continuity & Workspace fabric ports.
    pub const CONTINUITY_PORT_VERSION: &str = "v1";

    pub const CONTINUITY_DATASPACE_PORT_ID: &str = "onix.mesh.continuity.dataspace.v1";
    pub const MESH_DROP_PORT_ID: &str = "onix.mesh.drop.v1";
    pub const MESH_LEASE_PORT_ID: &str = "onix.mesh.lease.v1";
    pub const MESH_LENS_PORT_ID: &str = "onix.mesh.lens.v1";

    pub const CONTINUITY_WORKSPACE_PORT_IDS: [&str; 4] = [
        CONTINUITY_DATASPACE_PORT_ID,
        MESH_DROP_PORT_ID,
        MESH_LEASE_PORT_ID,
        MESH_LENS_PORT_ID,
    ];
}
mod refs {
    pub const CONTINUITY_ASSERTION_SCHEMA_REF: &str = "onix.mesh.aspen.assertion.v1";
    pub const CONTINUITY_SYNC_REQUEST_SCHEMA_REF: &str = "onix.mesh.continuity.sync-request.v1";
    pub const CONTINUITY_RETRACTION_RECEIPT_SCHEMA_REF: &str = "onix.mesh.continuity.retraction-receipt.v1";
    pub const MESH_DROP_ENVELOPE_SCHEMA_REF: &str = "onix.mesh.drop.envelope.v1";
    pub const MESH_DROP_RECEIPT_SCHEMA_REF: &str = "onix.mesh.drop.receipt.v1";
    pub const MESH_LEASE_REQUEST_SCHEMA_REF: &str = "onix.mesh.lease.request.v1";
    pub const MESH_LEASE_REVOCATION_SCHEMA_REF: &str = "onix.mesh.lease.revocation.v1";
    pub const MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF: &str = "onix.mesh.lease.grant-receipt.v1";
    pub const MESH_LEASE_REVOCATION_RECEIPT_SCHEMA_REF: &str = "onix.mesh.lease.revocation-receipt.v1";
    pub const MESH_LENS_QUERY_SCHEMA_REF: &str = "onix.mesh.lens.query.v1";
    pub const MESH_LENS_RESULT_SCHEMA_REF: &str = "onix.mesh.lens.result.v1";

    /// Explicit workload-neutral non-claims attached to every `onix.mesh.*` Continuity fabric port.
    pub const CONTINUITY_WORKLOAD_NEUTRAL_NON_CLAIMS: [&str; 4] = [
        "no-ui-widgets-in-aspen",
        "no-wayland-or-compositor-protocols-in-aspen",
        "no-desktop-or-mobile-workload-semantics-in-aspen",
        "default-off-requires-explicit-host-policy-opt-in",
    ];
}
/// Bounded canonical packed Preserves framing ceilings enforced before extension delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinuityFrameCeilings {
    pub max_frame_bytes: u64,
    pub max_depth: u64,
    pub max_nodes: u64,
    pub max_container_items: u64,
}

/// Static wire substrate, digest domain, framing ceilings, and non-claims for one Continuity port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinuityPortWireSpec {
    pub port_id: &'static str,
    pub alpn: &'static str,
    pub content_digest_domain: &'static str,
    pub ceilings: ContinuityFrameCeilings,
    pub workload_neutral_non_claims: &'static [&'static str],
}

/// Host-level opt-in policy for the optional `onix.mesh.*` fabric ports.
///
/// Default construction disables every `onix.mesh.*` port so default-off nodes advertise zero
/// Continuity ports and deny unsolicited inbound frames before dispatch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContinuityHostPolicy {
    enabled_ports: alloc::collections::BTreeSet<&'static str>,
}

/// Active service-generation binding for one admitted Continuity fabric port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityActiveBinding {
    pub binding: FabricPortBinding,
    pub extension_id: String,
    pub service_generation: u64,
    pub wire_spec: ContinuityPortWireSpec,
}

/// Fail-closed issues emitted by Continuity host policy and active-generation port routing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContinuityPortIssue {
    UnknownContinuityPort(String),
    InvalidExtensionId(String),
    RegistryResolutionDenied(Vec<FabricPortIssue>),
    DuplicateActiveBinding {
        port_id: String,
        active_extension_id: String,
        active_generation: u64,
    },
    StaleGeneration {
        port_id: String,
        min_generation: u64,
        presented_generation: u64,
    },
    UnsolicitedPortFrame {
        port_id: String,
    },
    ActiveGenerationMismatch {
        port_id: String,
        active_generation: u64,
        presented_generation: u64,
    },
    BindingNotOwned {
        port_id: String,
        extension_id: String,
    },
}

/// Pure `#![no_std]` fail-closed router tracking active `onix.mesh.*` bindings and generation
/// fences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContinuityPortRouter {
    active_bindings: alloc::collections::BTreeMap<&'static str, ContinuityActiveBinding>,
    fenced_generations: alloc::collections::BTreeMap<&'static str, u64>,
}

impl ContinuityHostPolicy {
    /// Returns the default-off host policy advertising zero `onix.mesh.*` fabric ports.
    pub fn default_off() -> Self {
        Self::default()
    }

    /// Explicitly opts into one canonical `onix.mesh.*` fabric port, rejecting unknown IDs.
    pub fn enable_port(&mut self, port_id: &str) -> Result<(), ContinuityPortIssue> {
        let Some(spec) = continuity_port_wire_spec(port_id) else {
            return Err(ContinuityPortIssue::UnknownContinuityPort(port_id.to_string()));
        };
        self.enabled_ports.insert(spec.port_id);
        Ok(())
    }

    /// Returns `true` only when `port_id` was explicitly enabled in host policy.
    pub fn is_port_enabled(&self, port_id: &str) -> bool {
        self.enabled_ports.contains(port_id)
    }

    /// Returns the sorted list of `onix.mesh.*` ports advertised on `molten/mesh-pool/2`.
    pub fn advertised_ports(&self) -> Vec<&'static str> {
        self.enabled_ports.iter().copied().collect()
    }
}

/// Port, owning extension, and expected generation fence for unbinding a Continuity port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortUnbindRequest<'a> {
    pub port_id: &'a str,
    pub extension_id: &'a str,
    pub service_generation: u64,
}

impl ContinuityPortRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the sorted list of actively bound `onix.mesh.*` ports.
    pub fn advertised_ports(&self) -> Vec<&'static str> {
        self.active_bindings.keys().copied().collect()
    }

    /// Returns the active binding for `port_id`, if any.
    pub fn active_binding(&self, port_id: &str) -> Option<&ContinuityActiveBinding> {
        self.active_bindings.get(port_id)
    }

    /// Resolves and binds a Continuity fabric port for `(extension_id, service_generation)`.
    ///
    /// Rejects disabled, unknown, version-mismatched, over-authorizing, duplicate-active, or
    /// stale-generation bindings fail-closed while leaving existing bindings untouched.
    // r[impl molten.fabric_transport.continuity_workspace_port_registry]
    pub fn bind_port(
        &mut self,
        registry: &FabricPortRegistry,
        requirement: &FabricPortRequirement,
        extension_id: &str,
        service_generation: u64,
    ) -> Result<ContinuityActiveBinding, ContinuityPortIssue> {
        if !crate::fabric::valid_fabric_token(extension_id) {
            return Err(ContinuityPortIssue::InvalidExtensionId(extension_id.to_string()));
        }
        let Some(wire_spec) = continuity_port_wire_spec(&requirement.port_id) else {
            return Err(ContinuityPortIssue::UnknownContinuityPort(requirement.port_id.clone()));
        };
        let binding = resolve_fabric_port_binding(registry, requirement)
            .map_err(ContinuityPortIssue::RegistryResolutionDenied)?;
        if let Some(existing) = self.active_bindings.get(wire_spec.port_id) {
            return Err(ContinuityPortIssue::DuplicateActiveBinding {
                port_id: wire_spec.port_id.to_string(),
                active_extension_id: existing.extension_id.clone(),
                active_generation: existing.service_generation,
            });
        }
        if let Some(fenced_through) = self.fenced_generations.get(wire_spec.port_id).copied()
            && service_generation <= fenced_through
        {
            return Err(ContinuityPortIssue::StaleGeneration {
                port_id: wire_spec.port_id.to_string(),
                min_generation: fenced_through.saturating_add(1),
                presented_generation: service_generation,
            });
        }
        let active = ContinuityActiveBinding {
            binding,
            extension_id: extension_id.to_string(),
            service_generation,
            wire_spec,
        };
        self.active_bindings.insert(wire_spec.port_id, active.clone());
        debug_assert!(self.active_bindings.contains_key(wire_spec.port_id));
        debug_assert_eq!(active.extension_id, extension_id);
        Ok(active)
    }

    /// Unbinds an active Continuity port and advances its generation fence so superseded
    /// generations can never re-bind or deliver delayed frames.
    pub fn unbind_port(&mut self, request: PortUnbindRequest<'_>) -> Result<(), ContinuityPortIssue> {
        let PortUnbindRequest {
            port_id,
            extension_id,
            service_generation,
        } = request;
        let Some(spec) = continuity_port_wire_spec(port_id) else {
            return Err(ContinuityPortIssue::UnknownContinuityPort(port_id.to_string()));
        };
        let Some(existing) = self.active_bindings.get(spec.port_id) else {
            return Err(ContinuityPortIssue::BindingNotOwned {
                port_id: port_id.to_string(),
                extension_id: extension_id.to_string(),
            });
        };
        if existing.extension_id != extension_id {
            return Err(ContinuityPortIssue::BindingNotOwned {
                port_id: port_id.to_string(),
                extension_id: extension_id.to_string(),
            });
        }
        if existing.service_generation != service_generation {
            return Err(ContinuityPortIssue::ActiveGenerationMismatch {
                port_id: port_id.to_string(),
                active_generation: existing.service_generation,
                presented_generation: service_generation,
            });
        }
        self.active_bindings.remove(spec.port_id);
        let prior = self.fenced_generations.get(spec.port_id).copied().unwrap_or(0);
        self.fenced_generations.insert(spec.port_id, prior.max(service_generation));
        debug_assert!(!self.active_bindings.contains_key(spec.port_id));
        debug_assert!(self.fenced_generations[spec.port_id] >= service_generation);
        Ok(())
    }

    /// Preflights inbound frame routing before any payload decoding or extension delivery.
    // r[impl molten.fabric_transport.continuity_workspace_workload_neutrality]
    pub fn admit_inbound_frame_route(
        &self,
        port_id: &str,
        service_generation: u64,
    ) -> Result<&ContinuityActiveBinding, ContinuityPortIssue> {
        let Some(active) = self.active_bindings.get(port_id) else {
            return Err(ContinuityPortIssue::UnsolicitedPortFrame {
                port_id: port_id.to_string(),
            });
        };
        if active.service_generation != service_generation {
            return Err(ContinuityPortIssue::ActiveGenerationMismatch {
                port_id: port_id.to_string(),
                active_generation: active.service_generation,
                presented_generation: service_generation,
            });
        }
        Ok(active)
    }
}

pub use ports::*;
pub use refs::*;
