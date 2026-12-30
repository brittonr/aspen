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

#[path = "continuity_lease/checks.rs"]
mod checks;
#[path = "continuity_lease/codec.rs"]
mod codec;
#[path = "continuity_lease/model.rs"]
mod model;

pub use model::AdmittedContinuityLease;
pub use model::AttenuatedContinuityLeaseDelegation;
pub use model::ContinuityLeaseDenial;
pub use model::ContinuityLeaseDenialKind;
pub use model::ContinuityLeaseReceipt;
pub use model::LeaseRequestAssertion;
pub use model::ParentContinuityDelegation;

/// Canonical schema tag for Continuity lease denial Preserves receipts.
pub const MESH_LEASE_DENIAL_RECEIPT_SCHEMA_REF: &str = "onix.mesh.lease.denial-receipt.v1";
/// Hard upper bound on `onix.mesh.lease.v1` Continuity UCAN lease TTL in seconds (`<= 15m`).
pub const MAX_CONTINUITY_LEASE_TTL_SECS: u64 = crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS;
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

/// Admits a biometric/hardware-key approved `onix.mesh.lease.v1` Continuity UCAN lease against
/// `parent` at injected time `now_secs`, requiring a non-constructible
/// [`VerifiedHardwareAttestationWitness`] bound to the canonical request digest.
// r[impl molten.authority.biometric_ucan_lease_binding]
pub fn admit_biometric_continuity_lease(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    attestation: Option<&crate::zero_trust::attestation::VerifiedHardwareAttestationWitness>,
    active_revocations: &[alloc::string::String],
    now_secs: u64,
) -> core::result::Result<AdmittedContinuityLease, alloc::boxed::Box<ContinuityLeaseDenial>> {
    let request_digest_ref = request.canonical_digest_ref();
    if let Err(kind) = checks::validate_request_and_parent(parent, request, active_revocations, now_secs) {
        return Err(alloc::boxed::Box::new(codec::build_denial_receipt(kind, &request_digest_ref)));
    }
    let Some(witness) = attestation else {
        return Err(alloc::boxed::Box::new(codec::build_denial_receipt(
            ContinuityLeaseDenialKind::MissingHardwareAttestationWitness,
            &request_digest_ref,
        )));
    };
    if !witness.matches_request_digest(&request_digest_ref) {
        return Err(alloc::boxed::Box::new(codec::build_denial_receipt(
            ContinuityLeaseDenialKind::AttestationDigestMismatch,
            &request_digest_ref,
        )));
    }
    if !witness.is_fresh_at(now_secs) {
        return Err(alloc::boxed::Box::new(codec::build_denial_receipt(
            ContinuityLeaseDenialKind::AttestationStaleOrFuture,
            &request_digest_ref,
        )));
    }

    Ok(codec::build_admitted_lease(&codec::LeaseGrantContext {
        parent,
        request,
        witness,
        request_digest_ref: &request_digest_ref,
        now_secs,
    }))
}

/// Attenuates an already admitted [`AttenuatedContinuityLeaseDelegation`] into a strictly narrower
/// or equal child lease, preserving all parent caveats, revocation chain refs, and `<= 900s` TTL.
// r[impl molten.authority.biometric_ucan_lease_binding]
pub fn attenuate_continuity_lease(
    parent_lease: &AttenuatedContinuityLeaseDelegation,
    child_request: &LeaseRequestAssertion,
    attestation: Option<&crate::zero_trust::attestation::VerifiedHardwareAttestationWitness>,
    active_revocations: &[alloc::string::String],
    now_secs: u64,
) -> core::result::Result<AdmittedContinuityLease, alloc::boxed::Box<ContinuityLeaseDenial>> {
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
    active_revocations: &[alloc::string::String],
    now_secs: u64,
) -> core::result::Result<(), alloc::boxed::Box<ContinuityLeaseDenial>> {
    if now_secs >= lease.expires_at_secs {
        return Err(alloc::boxed::Box::new(codec::build_denial_receipt(
            ContinuityLeaseDenialKind::ExpiredOrZeroTtl,
            &lease.lease_ref,
        )));
    }
    for candidate in core::iter::once(&lease.lease_ref)
        .chain(core::iter::once(&lease.revocation_ref))
        .chain(core::iter::once(&lease.parent_delegation_ref))
        .chain(core::iter::once(&lease.issuer_ref))
        .chain(core::iter::once(&lease.holder_ref))
        .chain(lease.revocation_chain_refs.iter())
    {
        if active_revocations.contains(candidate) {
            return Err(alloc::boxed::Box::new(codec::build_denial_receipt(
                ContinuityLeaseDenialKind::LeaseOrDelegationRevoked(candidate.clone()),
                &lease.lease_ref,
            )));
        }
    }
    Ok(())
}
