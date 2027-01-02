use super::*;

/// Fail-closed validation errors for Continuity namespace descriptors and assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContinuityError {
    InvalidToken {
        field: &'static str,
        detail: String,
    },
    EmptyAllowlist(&'static str),
    CapacityExceeded(&'static str),
    InvalidLeaseTtl {
        ttl_ticks: u64,
        max_ticks: u64,
    },
    InvalidGrantTtl {
        ttl_ticks: u64,
        max_ticks: u64,
    },
    UnknownNamespace(String),
    SpoofedOriginSender {
        authenticated_sender: String,
        claimed_origin: String,
    },
    UnauthorizedNamespace {
        peer_node: String,
        namespace_id: String,
        detail: String,
    },
    UnauthorizedRetraction {
        authenticated_sender: String,
        namespace_id: String,
        detail: String,
    },
    FenceJumpOutOfBounds {
        current_fence: u64,
        presented_fence: u64,
    },
    UndeclaredSchemaRef {
        schema_ref: String,
    },
    UndeclaredRecordKind {
        label: String,
    },
    NonCanonicalOrOversizedPayload {
        detail: String,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    LeaseExpired {
        now_tick: u64,
        lease_expires_tick: u64,
    },
    StaleGeneration {
        min_generation: u64,
        presented_generation: u64,
    },
    StaleLeaseEpoch {
        min_epoch: u64,
        presented_epoch: u64,
    },
    CapabilityRevoked {
        capability_id: String,
    },
    FederatedFault(String),
}

impl ContinuityError {
    pub const fn reason_code(&self) -> &'static str {
        match self {
            Self::InvalidToken { .. } => "invalid-token",
            Self::EmptyAllowlist(_) => "empty-allowlist",
            Self::CapacityExceeded(_) => "capacity-exceeded",
            Self::InvalidLeaseTtl { .. } => "invalid-lease-ttl",
            Self::InvalidGrantTtl { .. } => "invalid-grant-ttl",
            Self::UnknownNamespace(_) => "unknown-namespace",
            Self::SpoofedOriginSender { .. } => "spoofed-origin-sender",
            Self::UnauthorizedNamespace { .. } => "unauthorized-namespace",
            Self::UnauthorizedRetraction { .. } => "unauthorized-retraction",
            Self::FenceJumpOutOfBounds { .. } => "fence-jump-out-of-bounds",
            Self::UndeclaredSchemaRef { .. } => "undeclared-schema-ref",
            Self::UndeclaredRecordKind { .. } => "undeclared-record-kind",
            Self::NonCanonicalOrOversizedPayload { .. } => "noncanonical-or-oversized-payload",
            Self::TickRegression { .. } => "tick-regression",
            Self::LeaseExpired { .. } => "lease-expired",
            Self::StaleGeneration { .. } => "stale-generation",
            Self::StaleLeaseEpoch { .. } => "stale-lease-epoch",
            Self::CapabilityRevoked { .. } => "capability-revoked",
            Self::FederatedFault(_) => "federated-fault",
        }
    }
}

/// Validates a Continuity namespace descriptor before admission.
// r[impl molten.remote_dataspace.continuity_namespaces]
pub fn validate_namespace_descriptor(descriptor: &ContinuityNamespaceDescriptor) -> Result<(), ContinuityError> {
    check_continuity_token(molten_preserves_core::view::FieldLabel("namespace_id"), &descriptor.namespace_id)?;
    check_continuity_token(molten_preserves_core::view::FieldLabel("owning_extension"), &descriptor.owning_extension)?;
    check_continuity_token(molten_preserves_core::view::FieldLabel("capability_scope"), &descriptor.capability_scope)?;
    if descriptor.authority_nodes.len() > MAX_CONTINUITY_AUTHORITY_NODES {
        return Err(ContinuityError::CapacityExceeded("authority_nodes"));
    }
    for authority in &descriptor.authority_nodes {
        check_continuity_token(molten_preserves_core::view::FieldLabel("authority_node"), authority)?;
    }
    if descriptor.allowed_schema_refs.is_empty() {
        return Err(ContinuityError::EmptyAllowlist("allowed_schema_refs"));
    }
    if descriptor.allowed_record_kinds.is_empty() {
        return Err(ContinuityError::EmptyAllowlist("allowed_record_kinds"));
    }
    for schema_ref in &descriptor.allowed_schema_refs {
        check_continuity_token(molten_preserves_core::view::FieldLabel("schema_ref"), schema_ref)?;
    }
    if descriptor.max_lease_ttl_ticks == 0 || descriptor.max_lease_ttl_ticks > MAX_CONTINUITY_LEASE_TTL_TICKS {
        return Err(ContinuityError::InvalidLeaseTtl {
            ttl_ticks: descriptor.max_lease_ttl_ticks,
            max_ticks: MAX_CONTINUITY_LEASE_TTL_TICKS,
        });
    }
    debug_assert!(!descriptor.allowed_schema_refs.is_empty());
    debug_assert!(!descriptor.allowed_record_kinds.is_empty());
    Ok(())
}

/// Validates a packed Continuity assertion strictly on canonical Preserves shape/depth/byte
/// ceilings and allowed schema-ref + top-level record label without inspecting payload internals.
// r[impl molten.remote_dataspace.continuity_namespaces]
pub fn validate_continuity_payload(
    namespace: &ContinuityNamespaceDescriptor,
    grant: &ContinuityPeerGrant,
    schema_ref: &str,
    packed_bytes: &[u8],
) -> Result<ValidatedContinuityAssertion, ContinuityError> {
    if !namespace.allowed_schema_refs.contains(schema_ref) || !grant.allowed_schema_refs.contains(schema_ref) {
        return Err(ContinuityError::UndeclaredSchemaRef {
            schema_ref: schema_ref.to_string(),
        });
    }
    let decoded =
        molten_preserves_core::reader::decode_canonical(packed_bytes, &namespace.shape_bounds.decode_limits())
            .map_err(|err| ContinuityError::NonCanonicalOrOversizedPayload {
                detail: format!("{err}"),
            })?;
    let molten_preserves_core::model::PackedValue::Record(record) = &decoded else {
        return Err(ContinuityError::NonCanonicalOrOversizedPayload {
            detail: "Continuity assertion payload must be a symbol-labelled Preserves record".to_string(),
        });
    };
    let label = record.label.as_symbol().ok_or_else(|| ContinuityError::NonCanonicalOrOversizedPayload {
        detail: "Continuity assertion record label must be a symbol".to_string(),
    })?;
    let Some(kind) = ContinuityAssertionKind::from_record_label(label) else {
        return Err(ContinuityError::UndeclaredRecordKind {
            label: label.to_string(),
        });
    };
    if !namespace.allowed_record_kinds.contains(&kind) || !grant.allowed_record_kinds.contains(&kind) {
        return Err(ContinuityError::UndeclaredRecordKind {
            label: label.to_string(),
        });
    }
    debug_assert!(namespace.allowed_schema_refs.contains(schema_ref));
    debug_assert!(grant.allowed_record_kinds.contains(&kind));
    Ok(ValidatedContinuityAssertion {
        kind,
        value: crate::datum::RuntimeValue::new(decoded),
    })
}

pub(in crate::lineage) fn check_continuity_token(
    field: molten_preserves_core::view::FieldLabel<'static>,
    value: &str,
) -> Result<(), ContinuityError> {
    crate::dataspace::facets::validate_facet_token(field, value).map_err(|err| ContinuityError::InvalidToken {
        field: field.as_str(),
        detail: format!("{err}"),
    })
}
