//! Canonical Preserves projection and strict preflight framing for the optional `onix.mesh.*`
//! Continuity and Workspace fabric ports over `IrohPeerMesh` (`molten/mesh-pool/2`).

use super::encode::*;
use super::*;

pub const CONTINUITY_PORT_BINDING_RECEIPT_SCHEMA: &str = "molten.fabric.continuity-port-binding-receipt.v1";
pub const CONTINUITY_FRAME_DENIAL_RECEIPT_SCHEMA: &str = "molten.fabric.continuity-frame-denial-receipt.v1";

/// Input parameters for resolving and canonically projecting one Continuity fabric port binding.
#[derive(Debug, Clone, Copy)]
pub struct ContinuityPortBindInput<'a> {
    pub policy: &'a ContinuityHostPolicy,
    pub conformance_ref: &'a str,
    pub requirement: &'a FabricPortRequirement,
    pub extension_id: &'a str,
    pub service_generation: u64,
}

/// Input parameters for preflighting one inbound Continuity fabric frame.
#[derive(Debug, Clone, Copy)]
pub struct ContinuityFramePreflightInput<'a> {
    pub authenticated_peer_id: &'a str,
    pub port_id: &'a str,
    pub service_generation: u64,
    pub raw_packed_bytes: &'a [u8],
    pub expected_digest: Option<&'a str>,
}

/// Canonical Preserves binding receipts for an explicitly admitted `onix.mesh.*` fabric port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalContinuityPortBinding {
    pub port_binding: CanonicalPortBinding,
    pub active: ContinuityActiveBinding,
    pub wire_receipt_ref: String,
    pub wire_receipt_value: preserves::IOValue,
}

/// Strict preflight result for a canonical packed Preserves frame traversing an `onix.mesh.*` port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedContinuityFrame {
    pub authenticated_peer_id: String,
    pub port_id: String,
    pub service_generation: u64,
    pub alpn: &'static str,
    pub digest_ref: String,
    pub payload: molten_preserves_core::model::PackedValue,
    pub canonical_bytes: Vec<u8>,
}

/// Fail-closed reason an inbound Continuity fabric frame was denied before delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContinuityFrameDenialReason {
    UnauthenticatedPeer,
    UnsolicitedPortFrame,
    GenerationMismatch,
    NonCanonicalOrOversizedPreserves,
    MalformedContentDigest,
    DigestMismatch,
}

impl ContinuityFrameDenialReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnauthenticatedPeer => "unauthenticated-peer",
            Self::UnsolicitedPortFrame => "unsolicited-port-frame",
            Self::GenerationMismatch => "generation-mismatch",
            Self::NonCanonicalOrOversizedPreserves => "noncanonical-or-oversized-preserves",
            Self::MalformedContentDigest => "malformed-content-digest",
            Self::DigestMismatch => "digest-mismatch",
        }
    }
}

/// Canonical Preserves denial receipt emitted when an inbound Continuity frame is rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityFrameDenialReceipt {
    pub port_id: String,
    pub reason: ContinuityFrameDenialReason,
    pub detail: String,
    pub receipt_ref: String,
    pub value: preserves::IOValue,
}

/// Resolves, activates, and projects one explicitly admitted `onix.mesh.*` Continuity fabric port
/// into canonical `molten.fabric.port-descriptor.v1`, `molten.fabric.port-registry.v1`,
/// `molten.fabric.port-binding.v1`, and `molten.fabric.continuity-port-binding-receipt.v1` values.
// r[impl molten.fabric_transport.continuity_workspace_port_registry]
// r[impl molten.fabric_transport.continuity_workspace_workload_neutrality]
pub fn resolve_canonical_continuity_port_binding(
    router: &mut ContinuityPortRouter,
    input: ContinuityPortBindInput<'_>,
) -> molten_node_host::error::Result<CanonicalContinuityPortBinding> {
    let registry = build_continuity_port_registry(input.policy, input.conformance_ref)
        .map_err(|issues| validation_error("continuity fabric port registry", &issues))?;
    let active = router
        .bind_port(&registry, input.requirement, input.extension_id, input.service_generation)
        .map_err(|issue| validation_error("continuity fabric port binding", &issue))?;
    let port_binding = resolve_canonical_port_binding(registry.descriptors(), input.requirement)?;
    let wire_receipt_value = continuity_wire_binding_value(&active, &port_binding.binding_ref);
    let wire_receipt_ref = molten_preserves_shell::canonical_hash(&wire_receipt_value)?;
    Ok(CanonicalContinuityPortBinding {
        port_binding,
        active,
        wire_receipt_ref,
        wire_receipt_value,
    })
}

/// Preflights one inbound Continuity frame before any extension or dataspace delivery.
///
/// Enforces active route & generation binding, strict canonical packed Preserves decoding with
/// explicit byte/depth/node/item ceilings (rejecting annotations, trailing bytes, and non-minimal
/// encodings), and domain-separated lowercase `blake3:` content identity.
// r[impl molten.fabric_transport.continuity_workspace_port_registry]
// r[impl molten.fabric_transport.continuity_workspace_workload_neutrality]
pub fn preflight_continuity_frame(
    router: &ContinuityPortRouter,
    input: ContinuityFramePreflightInput<'_>,
) -> Result<AdmittedContinuityFrame, Box<ContinuityFrameDenialReceipt>> {
    validate_authenticated_peer(&input)?;
    let active = admit_active_route(router, input.port_id, input.service_generation)?;
    let limits = molten_preserves_core::reader::DecodeLimits {
        max_bytes: active.wire_spec.ceilings.max_frame_bytes,
        max_depth: active.wire_spec.ceilings.max_depth,
        max_nodes: active.wire_spec.ceilings.max_nodes,
        max_container_items: active.wire_spec.ceilings.max_container_items,
    };
    let payload = molten_preserves_core::reader::decode_canonical(input.raw_packed_bytes, &limits).map_err(|err| {
        Box::new(build_denial_receipt(DenialSpec {
            port_id: input.port_id,
            reason: ContinuityFrameDenialReason::NonCanonicalOrOversizedPreserves,
            detail: &format!("{err}"),
        }))
    })?;
    let derived = verify_frame_digest(&input, active.wire_spec.content_digest_domain)?;
    debug_assert!(!input.authenticated_peer_id.is_empty());
    debug_assert_eq!(active.service_generation, input.service_generation);
    Ok(AdmittedContinuityFrame {
        authenticated_peer_id: input.authenticated_peer_id.to_string(),
        port_id: active.wire_spec.port_id.to_string(),
        service_generation: active.service_generation,
        alpn: active.wire_spec.alpn,
        digest_ref: derived.into_string(),
        payload,
        canonical_bytes: input.raw_packed_bytes.to_vec(),
    })
}

fn validate_authenticated_peer(
    input: &ContinuityFramePreflightInput<'_>,
) -> Result<(), Box<ContinuityFrameDenialReceipt>> {
    if input.authenticated_peer_id.is_empty()
        || input.authenticated_peer_id.len() > 256
        || !input
            .authenticated_peer_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
    {
        return Err(Box::new(build_denial_receipt(DenialSpec {
            port_id: input.port_id,
            reason: ContinuityFrameDenialReason::UnauthenticatedPeer,
            detail: "inbound continuity frame requires a valid transport-authenticated peer identity",
        })));
    }
    Ok(())
}

fn admit_active_route<'a>(
    router: &'a ContinuityPortRouter,
    port_id: &str,
    service_generation: u64,
) -> Result<&'a ContinuityActiveBinding, Box<ContinuityFrameDenialReceipt>> {
    match router.admit_inbound_frame_route(port_id, service_generation) {
        Ok(active) => Ok(active),
        Err(ContinuityPortIssue::UnsolicitedPortFrame { .. }) => Err(Box::new(build_denial_receipt(DenialSpec {
            port_id,
            reason: ContinuityFrameDenialReason::UnsolicitedPortFrame,
            detail: "port is disabled or unbound under current host policy",
        }))),
        Err(issue) => Err(Box::new(build_denial_receipt(DenialSpec {
            port_id,
            reason: ContinuityFrameDenialReason::GenerationMismatch,
            detail: &format!("{issue:?}"),
        }))),
    }
}

fn verify_frame_digest(
    input: &ContinuityFramePreflightInput<'_>,
    domain: &str,
) -> Result<molten_preserves_core::identity::ContentRef, Box<ContinuityFrameDenialReceipt>> {
    let derived = molten_preserves_core::identity::domain_ref(domain, input.raw_packed_bytes);
    if let Some(expected) = input.expected_digest {
        let parsed = molten_preserves_core::identity::ContentRef::parse(expected).map_err(|err| {
            Box::new(build_denial_receipt(DenialSpec {
                port_id: input.port_id,
                reason: ContinuityFrameDenialReason::MalformedContentDigest,
                detail: &format!("{err}"),
            }))
        })?;
        if parsed != derived {
            return Err(Box::new(build_denial_receipt(DenialSpec {
                port_id: input.port_id,
                reason: ContinuityFrameDenialReason::DigestMismatch,
                detail: &format!("expected {}, derived {}", parsed.as_str(), derived.as_str()),
            })));
        }
    }
    debug_assert!(!domain.is_empty());
    debug_assert!(!derived.as_str().is_empty());
    Ok(derived)
}

/// Computes the canonical domain-separated lowercase `blake3:` digest for canonical packed bytes on
/// a Continuity fabric port.
pub fn continuity_frame_digest(port_id: &str, canonical_packed_bytes: &[u8]) -> Option<String> {
    let spec = continuity_port_wire_spec(port_id)?;
    Some(molten_preserves_core::identity::domain_ref(spec.content_digest_domain, canonical_packed_bytes).into_string())
}

fn continuity_wire_binding_value(active: &ContinuityActiveBinding, binding_ref: &str) -> preserves::IOValue {
    molten_preserves_shell::record("continuity-port-binding-receipt-v1", vec![
        molten_preserves_shell::string(CONTINUITY_PORT_BINDING_RECEIPT_SCHEMA),
        field("port-id", molten_preserves_shell::string(active.wire_spec.port_id)),
        field("version", molten_preserves_shell::string(&active.binding.key.version)),
        field("extension-id", molten_preserves_shell::string(&active.extension_id)),
        field("service-generation", molten_preserves_shell::u64_value(active.service_generation)),
        field("alpn", molten_preserves_shell::string(active.wire_spec.alpn)),
        field("digest-domain", molten_preserves_shell::string(active.wire_spec.content_digest_domain)),
        field("binding-ref", molten_preserves_shell::string(binding_ref)),
        field(
            "framing-ceilings",
            molten_preserves_shell::record("frame-ceilings", vec![
                field("max-frame-bytes", molten_preserves_shell::u64_value(active.wire_spec.ceilings.max_frame_bytes)),
                field("max-depth", molten_preserves_shell::u64_value(active.wire_spec.ceilings.max_depth)),
                field("max-nodes", molten_preserves_shell::u64_value(active.wire_spec.ceilings.max_nodes)),
                field(
                    "max-container-items",
                    molten_preserves_shell::u64_value(active.wire_spec.ceilings.max_container_items),
                ),
            ]),
        ),
        field(
            "workload-neutral-non-claims",
            strings_value(active.wire_spec.workload_neutral_non_claims.iter().copied()),
        ),
        checks_value(&[
            "default-off-policy-respected",
            "iroh-mesh-pool-v2-bound",
            "packed-preserves-strict-canonical",
            "blake3-lowercase-domain-separated",
            "workload-neutral-core",
        ]),
    ])
}

struct DenialSpec<'a> {
    port_id: &'a str,
    reason: ContinuityFrameDenialReason,
    detail: &'a str,
}

fn build_denial_receipt(spec: DenialSpec<'_>) -> ContinuityFrameDenialReceipt {
    let value = molten_preserves_shell::record("continuity-frame-denial-receipt-v1", vec![
        molten_preserves_shell::string(CONTINUITY_FRAME_DENIAL_RECEIPT_SCHEMA),
        field("port-id", molten_preserves_shell::string(spec.port_id)),
        field("reason", molten_preserves_shell::string(spec.reason.as_str())),
        field("detail", molten_preserves_shell::string(spec.detail)),
        checks_value(&["denied-before-delivery", "no-fallback"]),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| {
        molten_preserves_core::identity::domain_ref(
            "molten.fabric.continuity-frame-denial-fallback.v1",
            spec.detail.as_bytes(),
        )
        .into_string()
    });
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!spec.reason.as_str().is_empty());
    ContinuityFrameDenialReceipt {
        port_id: spec.port_id.to_string(),
        reason: spec.reason,
        detail: spec.detail.to_string(),
        receipt_ref,
        value,
    }
}
