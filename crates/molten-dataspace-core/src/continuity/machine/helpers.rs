use super::*;

impl ContinuityReplica {
    pub(super) fn record_active_session_fence(&mut self, key: SessionKey, envelope: &ContinuityAssertionEnvelope) {
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        self.session_fences.insert(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(envelope.service_generation),
            fenced_through_generation: prior.fenced_through_generation,
            active_lease_epoch: prior.active_lease_epoch.max(envelope.lease_epoch),
            fenced_through_lease_epoch: prior.fenced_through_lease_epoch,
        });
    }

    pub(super) fn check_assertion_fences(
        &self,
        namespace: &ContinuityNamespaceDescriptor,
        grant: &ContinuityPeerGrant,
        envelope: &ContinuityAssertionEnvelope,
        now_tick: u64,
    ) -> Result<(), ContinuityError> {
        if !grant.can_assert || grant.expires_tick <= now_tick || grant.capability_id != envelope.capability_id {
            return Err(ContinuityError::UnauthorizedNamespace {
                peer_node: envelope.origin_node.clone(),
                namespace_id: envelope.namespace_id.clone(),
                detail: "grant expired, read-only, or capability_id mismatch".to_string(),
            });
        }
        if self.revoked_capabilities.contains(&envelope.capability_id) {
            return Err(ContinuityError::CapabilityRevoked {
                capability_id: envelope.capability_id.clone(),
            });
        }
        if envelope.lease_expires_tick <= now_tick {
            return Err(ContinuityError::LeaseExpired {
                now_tick,
                lease_expires_tick: envelope.lease_expires_tick,
            });
        }
        let ttl = envelope.lease_expires_tick.saturating_sub(now_tick);
        if ttl > namespace.max_lease_ttl_ticks {
            return Err(ContinuityError::InvalidLeaseTtl {
                ttl_ticks: ttl,
                max_ticks: namespace.max_lease_ttl_ticks,
            });
        }
        if envelope.service_generation < namespace.active_generation {
            return Err(ContinuityError::StaleGeneration {
                min_generation: namespace.active_generation,
                presented_generation: envelope.service_generation,
            });
        }
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        if let Some(fence) = self.session_fences.get(&key) {
            if fence.is_generation_stale(envelope.service_generation) {
                return Err(ContinuityError::StaleGeneration {
                    min_generation: fence.min_generation(),
                    presented_generation: envelope.service_generation,
                });
            }
            if fence.is_lease_epoch_stale(envelope.lease_epoch) {
                return Err(ContinuityError::StaleLeaseEpoch {
                    min_epoch: fence.min_lease_epoch(),
                    presented_epoch: envelope.lease_epoch,
                });
            }
        }
        debug_assert!(envelope.lease_expires_tick > now_tick);
        debug_assert!(envelope.service_generation >= namespace.active_generation);
        Ok(())
    }
}

pub(super) fn validate_query_pattern(
    namespace: &ContinuityNamespaceDescriptor,
    grant: &ContinuityPeerGrant,
    pattern_bytes: &[u8],
) -> Result<(crate::datum::RuntimeValue, crate::predicates::RuntimePattern), ContinuityError> {
    let packed =
        molten_preserves_core::reader::decode_canonical(pattern_bytes, &namespace.shape_bounds.decode_limits())
            .map_err(|err| ContinuityError::NonCanonicalOrOversizedPayload {
                detail: format!("{err}"),
            })?;
    let pattern_val = crate::datum::RuntimeValue::new(packed);
    const MAX_PATTERN_BYTES_U64: u64 = {
        const { assert!(usize::BITS <= u64::BITS) };
        MAX_INTEREST_PATTERN_BYTES as u64
    };
    let parsed = validate_interest_pattern(&pattern_val, MAX_PATTERN_BYTES_U64).map_err(|err| {
        ContinuityError::NonCanonicalOrOversizedPayload {
            detail: format!("{err}"),
        }
    })?;
    let pattern_label = match &parsed {
        crate::predicates::RuntimePattern::Record { label, .. } => Some(label.as_str()),
        crate::predicates::RuntimePattern::Exact(value) => value_record_label(value),
        crate::predicates::RuntimePattern::Wildcard { .. } => None,
    };
    let allowed_kind = pattern_label.and_then(ContinuityAssertionKind::from_record_label);
    if !allowed_kind.is_some_and(|kind| {
        namespace.allowed_record_kinds.contains(&kind) && grant.allowed_record_kinds.contains(&kind)
    }) {
        return Err(ContinuityError::UndeclaredRecordKind {
            label: pattern_label.unwrap_or("<wildcard>").to_string(),
        });
    }
    debug_assert!(allowed_kind.is_some());
    Ok((pattern_val, parsed))
}

#[derive(Clone, Copy)]
pub(in crate::lineage) struct NamespaceSession<'a> {
    pub(in crate::lineage) namespace_id: &'a str,
    pub(in crate::lineage) owner_session: &'a str,
}

#[derive(Clone, Copy)]
pub(in crate::lineage) struct DenialContext<'a> {
    pub(in crate::lineage) namespace_id: &'a str,
    pub(in crate::lineage) origin_node: &'a str,
}

pub(in crate::lineage) fn namespace_facet_id(session: NamespaceSession<'_>) -> String {
    format!("{}::{}", session.namespace_id, session.owner_session)
}

pub(in crate::lineage) fn split_namespace_facet_id(facet_id: &str) -> Option<(&str, &str)> {
    facet_id.split_once("::")
}

pub(in crate::lineage) fn filter_namespace_notifications(
    namespace_id: &str,
    notifications: Vec<FederatedNotification>,
) -> Vec<FederatedNotification> {
    let prefix = format!("{namespace_id}::");
    notifications
        .into_iter()
        .filter(|note| match note {
            FederatedNotification::Asserted {
                observer_facet,
                origin_facet,
                ..
            }
            | FederatedNotification::Retracted {
                observer_facet,
                origin_facet,
                ..
            } => observer_facet.starts_with(&prefix) && origin_facet.starts_with(&prefix),
            FederatedNotification::Revoked { .. } => true,
        })
        .collect()
}

pub(in crate::lineage) fn denial_from_err(ctx: DenialContext<'_>, err: ContinuityError) -> ContinuityDenialReceipt {
    let reason_code = err.reason_code();
    let detail = format!("{err:?}");
    build_denial_receipt(DenialReceiptInput {
        namespace_id: ctx.namespace_id,
        origin_node: ctx.origin_node,
        reason_code,
        detail,
    })
}
