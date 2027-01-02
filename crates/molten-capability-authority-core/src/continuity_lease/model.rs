//! Data models for biometric/hardware-key `onix.mesh.lease.v1` UCAN lease admission and
//! attenuation.

/// Parent Continuity delegation bounding every child lease minted or attenuated from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentContinuityDelegation {
    pub delegation_ref: alloc::string::String,
    pub issuer_ref: alloc::string::String,
    pub allowed_ports: alloc::vec::Vec<alloc::string::String>,
    pub namespace_prefix: alloc::string::String,
    pub allowed_operation_classes: alloc::vec::Vec<alloc::string::String>,
    pub max_bytes: u64,
    pub max_items: u64,
    pub expires_at_secs: u64,
    pub revocation_chain_refs: alloc::vec::Vec<alloc::string::String>,
    pub required_caveats: alloc::vec::Vec<alloc::string::String>,
}

/// `onix.mesh.lease.v1` request assertion specifying exact target ports, dataspace namespace,
/// operation classes, resource bounds, caveats, revocation ref, and finite expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRequestAssertion {
    pub schema: alloc::string::String,
    pub lease_port_id: alloc::string::String,
    pub parent_delegation_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub revocation_ref: alloc::string::String,
    pub target_ports: alloc::vec::Vec<alloc::string::String>,
    pub namespace_scope: alloc::string::String,
    pub operation_classes: alloc::vec::Vec<alloc::string::String>,
    pub max_bytes: u64,
    pub max_items: u64,
    pub expires_at_secs: u64,
    pub caveats: alloc::vec::Vec<alloc::string::String>,
    pub is_ambient_transport_identity_claim: bool,
}

impl LeaseRequestAssertion {
    /// Computes the canonical `blake3:` digest binding this request assertion and its parent
    /// delegation ref, excluding any private key or biometric payload material.
    #[must_use]
    pub fn canonical_digest_ref(&self) -> alloc::string::String {
        let ports = super::checks::sorted_dedup_strings(&self.target_ports)
            .into_iter()
            .map(|s| molten_preserves_core::build::string(&s))
            .collect();
        let ops = super::checks::sorted_dedup_strings(&self.operation_classes)
            .into_iter()
            .map(|s| molten_preserves_core::build::string(&s))
            .collect();
        let caveats = super::checks::sorted_dedup_strings(&self.caveats)
            .into_iter()
            .map(|s| molten_preserves_core::build::string(&s))
            .collect();
        let value = molten_preserves_core::build::record("onix-mesh-lease-request-assertion-v1", alloc::vec![
            molten_preserves_core::build::string(&self.schema),
            molten_preserves_core::build::record("lease-port-id", alloc::vec![molten_preserves_core::build::string(
                &self.lease_port_id
            )]),
            molten_preserves_core::build::record("parent-delegation-ref", alloc::vec![
                molten_preserves_core::build::string(&self.parent_delegation_ref)
            ]),
            molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
                &self.holder_ref
            )]),
            molten_preserves_core::build::record("revocation-ref", alloc::vec![molten_preserves_core::build::string(
                &self.revocation_ref
            )]),
            molten_preserves_core::build::record("target-ports", alloc::vec![molten_preserves_core::build::sequence(
                ports
            )]),
            molten_preserves_core::build::record("namespace-scope", alloc::vec![molten_preserves_core::build::string(
                &self.namespace_scope
            )]),
            molten_preserves_core::build::record("operation-classes", alloc::vec![
                molten_preserves_core::build::sequence(ops)
            ]),
            molten_preserves_core::build::record("max-bytes", alloc::vec![molten_preserves_core::build::u64_value(
                self.max_bytes
            )]),
            molten_preserves_core::build::record("max-items", alloc::vec![molten_preserves_core::build::u64_value(
                self.max_items
            )]),
            molten_preserves_core::build::record("expires-at-secs", alloc::vec![
                molten_preserves_core::build::u64_value(self.expires_at_secs)
            ]),
            molten_preserves_core::build::record("caveats", alloc::vec![molten_preserves_core::build::sequence(
                caveats
            )]),
            molten_preserves_core::build::record("ambient-transport-claim", alloc::vec![
                molten_preserves_core::build::bool_value(molten_preserves_core::build::BooleanAtom::from(
                    self.is_ambient_transport_identity_claim
                ))
            ]),
        ]);
        let digest = molten_preserves_core::build::canonical_hash(&value);
        debug_assert!(!digest.is_empty());
        debug_assert!(digest.starts_with("blake3:"));
        digest
    }
}

/// Exact typed fail-closed denial kinds emitted by `onix.mesh.lease.v1` admission & attenuation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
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
    UnsupportedContinuityPort(alloc::string::String),
    PortScopeEscalation(alloc::string::String),
    InvalidNamespaceScope,
    NamespaceScopeEscalation,
    UnsupportedOperationClass(alloc::string::String),
    OperationClassEscalation(alloc::string::String),
    ResourceBoundEscalation(&'static str),
    CollectionBoundExceeded(&'static str),
    UnknownCaveat(alloc::string::String),
    CaveatDroppedEscalation(alloc::string::String),
    LeaseOrDelegationRevoked(alloc::string::String),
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
    pub schema: alloc::string::String,
    pub decision: alloc::string::String,
    pub request_digest_ref: alloc::string::String,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Attenuated UCAN Continuity lease delegation carrying explicit expiry, scope, bounds, caveats,
/// and revocation chain (zero private key or raw biometric material).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttenuatedContinuityLeaseDelegation {
    pub lease_ref: alloc::string::String,
    pub parent_delegation_ref: alloc::string::String,
    pub issuer_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub target_ports: alloc::vec::Vec<alloc::string::String>,
    pub namespace_scope: alloc::string::String,
    pub operation_classes: alloc::vec::Vec<alloc::string::String>,
    pub max_bytes: u64,
    pub max_items: u64,
    pub issued_at_secs: u64,
    pub expires_at_secs: u64,
    pub caveats: alloc::vec::Vec<alloc::string::String>,
    pub revocation_ref: alloc::string::String,
    pub revocation_chain_refs: alloc::vec::Vec<alloc::string::String>,
    pub attestation_root: crate::zero_trust::attestation::HardwareAttestationRootKind,
    pub attestation_digest_ref: alloc::string::String,
}

/// Canonical Preserves admission receipt emitted on successful `onix.mesh.lease.v1` minting or
/// attenuation, strictly excluding private key and biometric bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityLeaseReceipt {
    pub schema: alloc::string::String,
    pub decision: alloc::string::String,
    pub lease_ref: alloc::string::String,
    pub request_digest_ref: alloc::string::String,
    pub parent_delegation_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub revocation_ref: alloc::string::String,
    pub expires_at_secs: u64,
    pub attestation_root: crate::zero_trust::attestation::HardwareAttestationRootKind,
    pub attestation_digest_ref: alloc::string::String,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Admitted Continuity UCAN lease paired with its canonical Preserves admission receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedContinuityLease {
    pub delegation: AttenuatedContinuityLeaseDelegation,
    pub receipt: ContinuityLeaseReceipt,
}
