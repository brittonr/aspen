//! Pure `#![no_std]` biometric/hardware-key UCAN lease admission and strict non-escalating
//! attenuation for `onix.mesh.lease.v1` (Continuity `t8`).
//!
//! # Security Invariants
//! - Admission and attenuation REQUIRE a non-constructible [`VerifiedHardwareAttestationWitness`]
//!   (NEVER a self-asserted `bool` with `Deserialize`), cryptographically bound to the canonical
//!   BLAKE3 digest of the [`LeaseRequestAssertion`] and its parent delegation ref.
//! - Enforces hard `<= 900s` (`15m`) TTL ceiling and strict non-escalation across target fabric
//!   ports, dataspace namespace scope, operation classes, resource bounds (`max_bytes`,
//!   `max_items`), expiry, and caveats.
//! - Unknown caveats, wider scopes, extended expiries, dropped caveats, missing revocation refs,
//!   revoked delegations, or ambient transport-identity claims deny fail-closed and emit canonical
//!   Preserves denial receipts while excluding private key and raw biometric material.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use molten_core::fabric::CONTINUITY_WORKSPACE_PORT_IDS;
use molten_core::fabric::MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF;
use molten_core::fabric::MESH_LEASE_PORT_ID;
use molten_core::fabric::MESH_LEASE_REQUEST_SCHEMA_REF;
use molten_preserves_core::build;
use molten_preserves_core::identity::validate_ref;
use molten_preserves_core::model::PackedValue;

use crate::zero_trust::attestation::HardwareAttestationRootKind;
use crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS;
use crate::zero_trust::attestation::VerifiedHardwareAttestationWitness;

/// Canonical schema tag for Continuity lease denial Preserves receipts.
pub const MESH_LEASE_DENIAL_RECEIPT_SCHEMA_REF: &str = "onix.mesh.lease.denial-receipt.v1";
/// Hard upper bound on `onix.mesh.lease.v1` Continuity UCAN lease TTL in seconds (`<= 15m`).
pub const MAX_CONTINUITY_LEASE_TTL_SECS: u64 = MAX_EPHEMERAL_LEASE_TTL_SECS;
/// Maximum number of target ports, operation classes, caveats, or delegation chain links.
pub const MAX_LEASE_LIST_ITEMS: usize = 32;
/// Maximum byte length of a Continuity namespace scope string.
pub const MAX_NAMESPACE_SCOPE_BYTES: usize = 128;

/// Closed vocabulary of supported Continuity lease operation classes.
pub const SUPPORTED_CONTINUITY_OPERATIONS: [&str; 6] =
    ["read", "write", "transfer", "query", "retract", "lease-attenuate"];

/// Closed vocabulary of known Continuity lease caveats (any unknown caveat denies fail-closed).
pub const KNOWN_CONTINUITY_CAVEATS: [&str; 6] = [
    "require-hardware-attestation",
    "require-biometric-presence",
    "require-hybrid-pq-transport",
    "single-session-only",
    "no-ambient-transport-identity",
    "revoke-on-disconnect",
];

/// Parent Continuity delegation bounding every child lease minted or attenuated from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentContinuityDelegation {
    pub delegation_ref: String,
    pub issuer_ref: String,
    pub allowed_ports: Vec<String>,
    pub namespace_prefix: String,
    pub allowed_operation_classes: Vec<String>,
    pub max_bytes: u64,
    pub max_items: u64,
    pub expires_at_secs: u64,
    pub revocation_chain_refs: Vec<String>,
    pub required_caveats: Vec<String>,
}

/// `onix.mesh.lease.v1` request assertion specifying exact target ports, dataspace namespace,
/// operation classes, resource bounds, caveats, revocation ref, and finite expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRequestAssertion {
    pub schema: String,
    pub lease_port_id: String,
    pub parent_delegation_ref: String,
    pub holder_ref: String,
    pub revocation_ref: String,
    pub target_ports: Vec<String>,
    pub namespace_scope: String,
    pub operation_classes: Vec<String>,
    pub max_bytes: u64,
    pub max_items: u64,
    pub expires_at_secs: u64,
    pub caveats: Vec<String>,
    pub is_ambient_transport_identity_claim: bool,
}

impl LeaseRequestAssertion {
    /// Computes the canonical `blake3:` digest binding this request assertion and its parent
    /// delegation ref, excluding any private key or biometric payload material.
    #[must_use]
    pub fn canonical_digest_ref(&self) -> String {
        let ports = sorted_dedup_strings(&self.target_ports).into_iter().map(|s| build::string(&s)).collect();
        let ops = sorted_dedup_strings(&self.operation_classes).into_iter().map(|s| build::string(&s)).collect();
        let caveats = sorted_dedup_strings(&self.caveats).into_iter().map(|s| build::string(&s)).collect();
        let value = build::record("onix-mesh-lease-request-assertion-v1", vec![
            build::string(&self.schema),
            build::record("lease-port-id", vec![build::string(&self.lease_port_id)]),
            build::record("parent-delegation-ref", vec![build::string(&self.parent_delegation_ref)]),
            build::record("holder-ref", vec![build::string(&self.holder_ref)]),
            build::record("revocation-ref", vec![build::string(&self.revocation_ref)]),
            build::record("target-ports", vec![build::sequence(ports)]),
            build::record("namespace-scope", vec![build::string(&self.namespace_scope)]),
            build::record("operation-classes", vec![build::sequence(ops)]),
            build::record("max-bytes", vec![build::u64_value(self.max_bytes)]),
            build::record("max-items", vec![build::u64_value(self.max_items)]),
            build::record("expires-at-secs", vec![build::u64_value(self.expires_at_secs)]),
            build::record("caveats", vec![build::sequence(caveats)]),
            build::record("ambient-transport-claim", vec![build::bool_value(self.is_ambient_transport_identity_claim)]),
        ]);
        build::canonical_hash(&value)
    }
}

/// Exact typed fail-closed denial kinds emitted by `onix.mesh.lease.v1` admission & attenuation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContinuityLeaseDenialKind {
    InvalidRequestSchema,
    InvalidLeasePortId,
    AmbientTransportIdentityForbidden,
    MissingOrInvalidRevocationRef,
    InvalidContentRef(&'static str),
    ParentDelegationMismatch,
    ParentExpired,
    ExpiredOrZeroTtl,
    TtlExceedsCeiling {
        requested_secs: u64,
        max_secs: u64,
    },
    ExpiryEscalation {
        requested_expires: u64,
        parent_expires: u64,
    },
    UnsupportedContinuityPort(String),
    PortScopeEscalation(String),
    InvalidNamespaceScope,
    NamespaceScopeEscalation,
    UnsupportedOperationClass(String),
    OperationClassEscalation(String),
    ResourceBoundEscalation(&'static str),
    CollectionBoundExceeded(&'static str),
    UnknownCaveat(String),
    CaveatDroppedEscalation(String),
    LeaseOrDelegationRevoked(String),
    MissingHardwareAttestationWitness,
    AttestationDigestMismatch,
    AttestationStaleOrFuture,
}

impl ContinuityLeaseDenialKind {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequestSchema => "lease-invalid-request-schema",
            Self::InvalidLeasePortId => "lease-invalid-lease-port-id",
            Self::AmbientTransportIdentityForbidden => "lease-ambient-transport-identity-forbidden",
            Self::MissingOrInvalidRevocationRef => "lease-missing-or-invalid-revocation-ref",
            Self::InvalidContentRef(_) => "lease-invalid-content-ref",
            Self::ParentDelegationMismatch => "lease-parent-delegation-mismatch",
            Self::ParentExpired => "lease-parent-expired",
            Self::ExpiredOrZeroTtl => "lease-expired-or-zero-ttl",
            Self::TtlExceedsCeiling { .. } => "lease-ttl-exceeds-900s-ceiling",
            Self::ExpiryEscalation { .. } => "lease-expiry-escalation",
            Self::UnsupportedContinuityPort(_) => "lease-unsupported-continuity-port",
            Self::PortScopeEscalation(_) => "lease-port-scope-escalation",
            Self::InvalidNamespaceScope => "lease-invalid-namespace-scope",
            Self::NamespaceScopeEscalation => "lease-namespace-scope-escalation",
            Self::UnsupportedOperationClass(_) => "lease-unsupported-operation-class",
            Self::OperationClassEscalation(_) => "lease-operation-class-escalation",
            Self::ResourceBoundEscalation(_) => "lease-resource-bound-escalation",
            Self::CollectionBoundExceeded(_) => "lease-collection-bound-exceeded",
            Self::UnknownCaveat(_) => "lease-unknown-caveat",
            Self::CaveatDroppedEscalation(_) => "lease-caveat-dropped-escalation",
            Self::LeaseOrDelegationRevoked(_) => "lease-or-delegation-revoked",
            Self::MissingHardwareAttestationWitness => "lease-missing-hardware-attestation-witness",
            Self::AttestationDigestMismatch => "lease-attestation-digest-mismatch",
            Self::AttestationStaleOrFuture => "lease-attestation-stale-or-future",
        }
    }
}

/// Canonical Preserves denial evidence returned whenever lease admission, attenuation, or
/// presentation fails closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityLeaseDenial {
    pub kind: ContinuityLeaseDenialKind,
    pub schema: String,
    pub decision: String,
    pub request_digest_ref: String,
    pub value: PackedValue,
    pub receipt_ref: String,
}

/// Attenuated UCAN Continuity lease delegation carrying explicit expiry, scope, bounds, caveats,
/// and revocation chain (zero private key or raw biometric material).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttenuatedContinuityLeaseDelegation {
    pub lease_ref: String,
    pub parent_delegation_ref: String,
    pub issuer_ref: String,
    pub holder_ref: String,
    pub target_ports: Vec<String>,
    pub namespace_scope: String,
    pub operation_classes: Vec<String>,
    pub max_bytes: u64,
    pub max_items: u64,
    pub issued_at_secs: u64,
    pub expires_at_secs: u64,
    pub caveats: Vec<String>,
    pub revocation_ref: String,
    pub revocation_chain_refs: Vec<String>,
    pub attestation_root: HardwareAttestationRootKind,
    pub attestation_digest_ref: String,
}

/// Canonical Preserves admission receipt emitted on successful `onix.mesh.lease.v1` minting or
/// attenuation, strictly excluding private key and biometric bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityLeaseReceipt {
    pub schema: String,
    pub decision: String,
    pub lease_ref: String,
    pub request_digest_ref: String,
    pub parent_delegation_ref: String,
    pub holder_ref: String,
    pub revocation_ref: String,
    pub expires_at_secs: u64,
    pub attestation_root: HardwareAttestationRootKind,
    pub attestation_digest_ref: String,
    pub value: PackedValue,
    pub receipt_ref: String,
}

/// Admitted Continuity UCAN lease paired with its canonical Preserves admission receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedContinuityLease {
    pub delegation: AttenuatedContinuityLeaseDelegation,
    pub receipt: ContinuityLeaseReceipt,
}

/// Admits a biometric/hardware-key approved `onix.mesh.lease.v1` Continuity UCAN lease against
/// `parent` at injected time `now_secs`, requiring a non-constructible
/// [`VerifiedHardwareAttestationWitness`] bound to the canonical request digest.
// r[impl molten.authority.biometric_ucan_lease_binding]
pub fn admit_biometric_continuity_lease(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    attestation: Option<&VerifiedHardwareAttestationWitness>,
    active_revocations: &[String],
    now_secs: u64,
) -> core::result::Result<AdmittedContinuityLease, Box<ContinuityLeaseDenial>> {
    let request_digest_ref = request.canonical_digest_ref();
    if let Err(kind) = validate_request_and_parent(parent, request, active_revocations, now_secs) {
        return Err(Box::new(build_denial_receipt(kind, &request_digest_ref)));
    }
    let Some(witness) = attestation else {
        return Err(Box::new(build_denial_receipt(
            ContinuityLeaseDenialKind::MissingHardwareAttestationWitness,
            &request_digest_ref,
        )));
    };
    if !witness.matches_request_digest(&request_digest_ref) {
        return Err(Box::new(build_denial_receipt(
            ContinuityLeaseDenialKind::AttestationDigestMismatch,
            &request_digest_ref,
        )));
    }
    if !witness.is_fresh_at(now_secs) {
        return Err(Box::new(build_denial_receipt(
            ContinuityLeaseDenialKind::AttestationStaleOrFuture,
            &request_digest_ref,
        )));
    }

    Ok(build_admitted_lease(parent, request, witness, &request_digest_ref, now_secs))
}

/// Attenuates an already admitted [`AttenuatedContinuityLeaseDelegation`] into a strictly narrower
/// or equal child lease, preserving all parent caveats, revocation chain refs, and `<= 900s` TTL.
// r[impl molten.authority.biometric_ucan_lease_binding]
pub fn attenuate_continuity_lease(
    parent_lease: &AttenuatedContinuityLeaseDelegation,
    child_request: &LeaseRequestAssertion,
    attestation: Option<&VerifiedHardwareAttestationWitness>,
    active_revocations: &[String],
    now_secs: u64,
) -> core::result::Result<AdmittedContinuityLease, Box<ContinuityLeaseDenial>> {
    let parent = ParentContinuityDelegation {
        delegation_ref: parent_lease.lease_ref.clone(),
        issuer_ref: parent_lease.holder_ref.clone(),
        allowed_ports: parent_lease.target_ports.clone(),
        namespace_prefix: parent_lease.namespace_scope.clone(),
        allowed_operation_classes: parent_lease.operation_classes.clone(),
        max_bytes: parent_lease.max_bytes,
        max_items: parent_lease.max_items,
        expires_at_secs: parent_lease.expires_at_secs,
        revocation_chain_refs: parent_lease.revocation_chain_refs.clone(),
        required_caveats: parent_lease.caveats.clone(),
    };
    admit_biometric_continuity_lease(&parent, child_request, attestation, active_revocations, now_secs)
}

/// Verifies a presented [`AttenuatedContinuityLeaseDelegation`] on stream bind or reconnect,
/// rejecting any lease whose `revocation_ref`, `lease_ref`, `issuer_ref`, `holder_ref`, or
/// parent chain ref appears in `active_revocations` even before its original expiry.
// r[impl molten.authority.midstream_observe_revocation]
pub fn verify_presented_continuity_lease(
    lease: &AttenuatedContinuityLeaseDelegation,
    active_revocations: &[String],
    now_secs: u64,
) -> core::result::Result<(), Box<ContinuityLeaseDenial>> {
    if now_secs >= lease.expires_at_secs {
        return Err(Box::new(build_denial_receipt(ContinuityLeaseDenialKind::ExpiredOrZeroTtl, &lease.lease_ref)));
    }
    for candidate in core::iter::once(&lease.lease_ref)
        .chain(core::iter::once(&lease.revocation_ref))
        .chain(core::iter::once(&lease.parent_delegation_ref))
        .chain(core::iter::once(&lease.issuer_ref))
        .chain(core::iter::once(&lease.holder_ref))
        .chain(lease.revocation_chain_refs.iter())
    {
        if active_revocations.contains(candidate) {
            return Err(Box::new(build_denial_receipt(
                ContinuityLeaseDenialKind::LeaseOrDelegationRevoked(candidate.clone()),
                &lease.lease_ref,
            )));
        }
    }
    Ok(())
}

fn validate_request_and_parent(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    active_revocations: &[String],
    now_secs: u64,
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if request.schema != MESH_LEASE_REQUEST_SCHEMA_REF {
        return Err(ContinuityLeaseDenialKind::InvalidRequestSchema);
    }
    if request.lease_port_id != MESH_LEASE_PORT_ID {
        return Err(ContinuityLeaseDenialKind::InvalidLeasePortId);
    }
    if request.is_ambient_transport_identity_claim {
        return Err(ContinuityLeaseDenialKind::AmbientTransportIdentityForbidden);
    }
    validate_refs_and_revocations(parent, request, active_revocations)?;
    validate_expiry_and_ttl(parent, request, now_secs)?;
    validate_ports_namespace_and_ops(parent, request)?;
    validate_bounds_and_caveats(parent, request)?;
    Ok(())
}

fn validate_refs_and_revocations(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    active_revocations: &[String],
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if validate_ref(&request.revocation_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::MissingOrInvalidRevocationRef);
    }
    if validate_ref(&request.holder_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("holder_ref"));
    }
    if validate_ref(&request.parent_delegation_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent_delegation_ref"));
    }
    if validate_ref(&parent.delegation_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent.delegation_ref"));
    }
    if validate_ref(&parent.issuer_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent.issuer_ref"));
    }
    if request.parent_delegation_ref != parent.delegation_ref {
        return Err(ContinuityLeaseDenialKind::ParentDelegationMismatch);
    }
    if parent.revocation_chain_refs.len() >= MAX_LEASE_LIST_ITEMS {
        return Err(ContinuityLeaseDenialKind::CollectionBoundExceeded("revocation_chain_refs"));
    }
    for r in &parent.revocation_chain_refs {
        if validate_ref(r).is_err() {
            return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent.revocation_chain_refs"));
        }
    }
    for check in core::iter::once(&parent.delegation_ref)
        .chain(core::iter::once(&parent.issuer_ref))
        .chain(core::iter::once(&request.holder_ref))
        .chain(core::iter::once(&request.revocation_ref))
        .chain(parent.revocation_chain_refs.iter())
    {
        if active_revocations.contains(check) {
            return Err(ContinuityLeaseDenialKind::LeaseOrDelegationRevoked(check.clone()));
        }
    }
    Ok(())
}

fn validate_expiry_and_ttl(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    now_secs: u64,
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if now_secs >= parent.expires_at_secs {
        return Err(ContinuityLeaseDenialKind::ParentExpired);
    }
    if request.expires_at_secs <= now_secs {
        return Err(ContinuityLeaseDenialKind::ExpiredOrZeroTtl);
    }
    if request.expires_at_secs > parent.expires_at_secs {
        return Err(ContinuityLeaseDenialKind::ExpiryEscalation {
            requested_expires: request.expires_at_secs,
            parent_expires: parent.expires_at_secs,
        });
    }
    let ttl = request.expires_at_secs.saturating_sub(now_secs);
    if ttl > MAX_CONTINUITY_LEASE_TTL_SECS {
        return Err(ContinuityLeaseDenialKind::TtlExceedsCeiling {
            requested_secs: ttl,
            max_secs: MAX_CONTINUITY_LEASE_TTL_SECS,
        });
    }
    Ok(())
}

fn validate_ports_namespace_and_ops(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if request.target_ports.is_empty() || request.target_ports.len() > MAX_LEASE_LIST_ITEMS {
        return Err(ContinuityLeaseDenialKind::CollectionBoundExceeded("target_ports"));
    }
    for port in &request.target_ports {
        if !CONTINUITY_WORKSPACE_PORT_IDS.contains(&port.as_str()) {
            return Err(ContinuityLeaseDenialKind::UnsupportedContinuityPort(port.clone()));
        }
        if !parent.allowed_ports.contains(port) {
            return Err(ContinuityLeaseDenialKind::PortScopeEscalation(port.clone()));
        }
    }

    if !is_valid_namespace(&parent.namespace_prefix) || !is_valid_namespace(&request.namespace_scope) {
        return Err(ContinuityLeaseDenialKind::InvalidNamespaceScope);
    }
    if !namespace_is_attenuated(&request.namespace_scope, &parent.namespace_prefix) {
        return Err(ContinuityLeaseDenialKind::NamespaceScopeEscalation);
    }

    if request.operation_classes.is_empty() || request.operation_classes.len() > MAX_LEASE_LIST_ITEMS {
        return Err(ContinuityLeaseDenialKind::CollectionBoundExceeded("operation_classes"));
    }
    for op in &request.operation_classes {
        if !SUPPORTED_CONTINUITY_OPERATIONS.contains(&op.as_str()) {
            return Err(ContinuityLeaseDenialKind::UnsupportedOperationClass(op.clone()));
        }
        if !parent.allowed_operation_classes.contains(op) {
            return Err(ContinuityLeaseDenialKind::OperationClassEscalation(op.clone()));
        }
    }
    Ok(())
}

fn validate_bounds_and_caveats(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if request.max_bytes == 0 || request.max_bytes > parent.max_bytes {
        return Err(ContinuityLeaseDenialKind::ResourceBoundEscalation("max_bytes"));
    }
    if request.max_items == 0 || request.max_items > parent.max_items {
        return Err(ContinuityLeaseDenialKind::ResourceBoundEscalation("max_items"));
    }
    if request.caveats.len() > MAX_LEASE_LIST_ITEMS {
        return Err(ContinuityLeaseDenialKind::CollectionBoundExceeded("caveats"));
    }
    for caveat in &request.caveats {
        if !KNOWN_CONTINUITY_CAVEATS.contains(&caveat.as_str()) {
            return Err(ContinuityLeaseDenialKind::UnknownCaveat(caveat.clone()));
        }
    }
    for required in &parent.required_caveats {
        if !request.caveats.contains(required) {
            return Err(ContinuityLeaseDenialKind::CaveatDroppedEscalation(required.clone()));
        }
    }
    Ok(())
}

fn build_admitted_lease(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    witness: &VerifiedHardwareAttestationWitness,
    request_digest_ref: &str,
    now_secs: u64,
) -> AdmittedContinuityLease {
    let target_ports = sorted_dedup_strings(&request.target_ports);
    let operation_classes = sorted_dedup_strings(&request.operation_classes);
    let caveats = sorted_dedup_strings(&request.caveats);
    let mut revocation_chain_refs = parent.revocation_chain_refs.clone();
    revocation_chain_refs.push(request.revocation_ref.clone());
    revocation_chain_refs.sort();
    revocation_chain_refs.dedup();

    let lease_val = build::record("onix-mesh-lease-delegation-v1", vec![
        build::record("parent-delegation-ref", vec![build::string(&parent.delegation_ref)]),
        build::record("issuer-ref", vec![build::string(&parent.issuer_ref)]),
        build::record("holder-ref", vec![build::string(&request.holder_ref)]),
        build::record("target-ports", vec![build::sequence(target_ports.iter().map(build::string).collect())]),
        build::record("namespace-scope", vec![build::string(&request.namespace_scope)]),
        build::record("operation-classes", vec![build::sequence(
            operation_classes.iter().map(build::string).collect(),
        )]),
        build::record("max-bytes", vec![build::u64_value(request.max_bytes)]),
        build::record("max-items", vec![build::u64_value(request.max_items)]),
        build::record("issued-at-secs", vec![build::u64_value(now_secs)]),
        build::record("expires-at-secs", vec![build::u64_value(request.expires_at_secs)]),
        build::record("caveats", vec![build::sequence(caveats.iter().map(build::string).collect())]),
        build::record("revocation-ref", vec![build::string(&request.revocation_ref)]),
        build::record("attestation-root", vec![build::string(witness.root_kind().as_str())]),
        build::record("attestation-digest-ref", vec![build::string(witness.attestation_digest_ref())]),
    ]);
    let lease_ref = build::canonical_hash(&lease_val);

    let receipt_val = build::record("onix-mesh-lease-grant-receipt-v1", vec![
        build::string(MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF),
        build::record("decision", vec![build::string("pass")]),
        build::record("lease-ref", vec![build::string(&lease_ref)]),
        build::record("request-digest-ref", vec![build::string(request_digest_ref)]),
        build::record("parent-delegation-ref", vec![build::string(&parent.delegation_ref)]),
        build::record("holder-ref", vec![build::string(&request.holder_ref)]),
        build::record("revocation-ref", vec![build::string(&request.revocation_ref)]),
        build::record("expires-at-secs", vec![build::u64_value(request.expires_at_secs)]),
        build::record("attestation-root", vec![build::string(witness.root_kind().as_str())]),
        build::record("attestation-digest-ref", vec![build::string(witness.attestation_digest_ref())]),
    ]);
    let receipt_ref = build::canonical_hash(&receipt_val);

    let delegation = AttenuatedContinuityLeaseDelegation {
        lease_ref: lease_ref.clone(),
        parent_delegation_ref: parent.delegation_ref.clone(),
        issuer_ref: parent.issuer_ref.clone(),
        holder_ref: request.holder_ref.clone(),
        target_ports,
        namespace_scope: request.namespace_scope.clone(),
        operation_classes,
        max_bytes: request.max_bytes,
        max_items: request.max_items,
        issued_at_secs: now_secs,
        expires_at_secs: request.expires_at_secs,
        caveats,
        revocation_ref: request.revocation_ref.clone(),
        revocation_chain_refs,
        attestation_root: witness.root_kind(),
        attestation_digest_ref: String::from(witness.attestation_digest_ref()),
    };
    let receipt = ContinuityLeaseReceipt {
        schema: String::from(MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF),
        decision: String::from("pass"),
        lease_ref,
        request_digest_ref: String::from(request_digest_ref),
        parent_delegation_ref: parent.delegation_ref.clone(),
        holder_ref: request.holder_ref.clone(),
        revocation_ref: request.revocation_ref.clone(),
        expires_at_secs: request.expires_at_secs,
        attestation_root: witness.root_kind(),
        attestation_digest_ref: String::from(witness.attestation_digest_ref()),
        value: receipt_val,
        receipt_ref,
    };
    AdmittedContinuityLease { delegation, receipt }
}

fn build_denial_receipt(kind: ContinuityLeaseDenialKind, request_digest_ref: &str) -> ContinuityLeaseDenial {
    let value = build::record("onix-mesh-lease-denial-receipt-v1", vec![
        build::string(MESH_LEASE_DENIAL_RECEIPT_SCHEMA_REF),
        build::record("decision", vec![build::string("deny")]),
        build::record("reason-code", vec![build::string(kind.code())]),
        build::record("request-digest-ref", vec![build::string(request_digest_ref)]),
    ]);
    let receipt_ref = build::canonical_hash(&value);
    ContinuityLeaseDenial {
        kind,
        schema: String::from(MESH_LEASE_DENIAL_RECEIPT_SCHEMA_REF),
        decision: String::from("deny"),
        request_digest_ref: String::from(request_digest_ref),
        value,
        receipt_ref,
    }
}

fn is_valid_namespace(scope: &str) -> bool {
    !scope.is_empty()
        && scope.len() <= MAX_NAMESPACE_SCOPE_BYTES
        && !scope.starts_with('.')
        && !scope.ends_with('.')
        && !scope.contains("..")
        && !scope.contains('*')
        && scope
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_'))
}

fn namespace_is_attenuated(child: &str, parent_prefix: &str) -> bool {
    if child == parent_prefix {
        return true;
    }
    let Some(rest) = child.strip_prefix(parent_prefix) else {
        return false;
    };
    rest.starts_with('.') && rest.len() > 1
}

fn sorted_dedup_strings(values: &[String]) -> Vec<String> {
    let mut out = values.to_vec();
    out.sort();
    out.dedup();
    out
}
