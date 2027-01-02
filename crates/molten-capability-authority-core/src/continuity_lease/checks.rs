//! Validation and non-escalation checks for `onix.mesh.lease.v1` Continuity UCAN leases.

use super::*;

pub(super) fn validate_request_and_parent(
    parent: &ParentContinuityDelegation,
    request: &LeaseRequestAssertion,
    active_revocations: &[alloc::string::String],
    now_secs: u64,
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if request.schema != molten_core::fabric::MESH_LEASE_REQUEST_SCHEMA_REF {
        return Err(ContinuityLeaseDenialKind::InvalidRequestSchema);
    }
    if request.lease_port_id != molten_core::fabric::MESH_LEASE_PORT_ID {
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
    active_revocations: &[alloc::string::String],
) -> core::result::Result<(), ContinuityLeaseDenialKind> {
    if molten_preserves_core::identity::validate_ref(&request.revocation_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::MissingOrInvalidRevocationRef);
    }
    if molten_preserves_core::identity::validate_ref(&request.holder_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("holder_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&request.parent_delegation_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent_delegation_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&parent.delegation_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent.delegation_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&parent.issuer_ref).is_err() {
        return Err(ContinuityLeaseDenialKind::InvalidContentRef("parent.issuer_ref"));
    }
    if request.parent_delegation_ref != parent.delegation_ref {
        return Err(ContinuityLeaseDenialKind::ParentDelegationMismatch);
    }
    if parent.revocation_chain_refs.len() >= MAX_LEASE_LIST_ITEMS {
        return Err(ContinuityLeaseDenialKind::CollectionBoundExceeded("revocation_chain_refs"));
    }
    for r in &parent.revocation_chain_refs {
        if molten_preserves_core::identity::validate_ref(r).is_err() {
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
    debug_assert_eq!(request.parent_delegation_ref, parent.delegation_ref);
    debug_assert!(parent.revocation_chain_refs.len() < MAX_LEASE_LIST_ITEMS);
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
    debug_assert!(ttl <= MAX_CONTINUITY_LEASE_TTL_SECS);
    debug_assert!(request.expires_at_secs <= parent.expires_at_secs);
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
        if !molten_core::fabric::CONTINUITY_WORKSPACE_PORT_IDS.contains(&port.as_str()) {
            return Err(ContinuityLeaseDenialKind::UnsupportedContinuityPort(port.clone()));
        }
        if !parent.allowed_ports.contains(port) {
            return Err(ContinuityLeaseDenialKind::PortScopeEscalation(port.clone()));
        }
    }

    if !is_valid_namespace(&parent.namespace_prefix) || !is_valid_namespace(&request.namespace_scope) {
        return Err(ContinuityLeaseDenialKind::InvalidNamespaceScope);
    }
    if !namespace_is_attenuated(NamespaceAttenuation {
        child: &request.namespace_scope,
        parent_prefix: &parent.namespace_prefix,
    }) {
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
    debug_assert!(!request.target_ports.is_empty());
    debug_assert!(!request.operation_classes.is_empty());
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
    debug_assert!(request.max_bytes <= parent.max_bytes);
    debug_assert!(request.max_items <= parent.max_items);
    Ok(())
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

struct NamespaceAttenuation<'a> {
    child: &'a str,
    parent_prefix: &'a str,
}

fn namespace_is_attenuated(input: NamespaceAttenuation<'_>) -> bool {
    let NamespaceAttenuation { child, parent_prefix } = input;
    if child == parent_prefix {
        return true;
    }
    let Some(rest) = child.strip_prefix(parent_prefix) else {
        return false;
    };
    rest.starts_with('.') && rest.len() > 1
}

pub(super) fn sorted_dedup_strings(values: &[alloc::string::String]) -> alloc::vec::Vec<alloc::string::String> {
    let mut out = values.to_vec();
    out.sort();
    out.dedup();
    out
}
