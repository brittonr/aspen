use super::*;

impl ContinuityReplica {
    pub(super) fn validate_assertion_admission(
        &mut self,
        authenticated_sender: &str,
        envelope: &ContinuityAssertionEnvelope,
        now_tick: u64,
    ) -> Result<ValidatedContinuityAssertion, ContinuityError> {
        if authenticated_sender != envelope.origin_node {
            return Err(ContinuityError::SpoofedOriginSender {
                authenticated_sender: authenticated_sender.to_string(),
                claimed_origin: envelope.origin_node.clone(),
            });
        }
        self.advance_tick(now_tick)?;
        if self.revoked_capabilities.contains(&envelope.capability_id) {
            return Err(ContinuityError::CapabilityRevoked {
                capability_id: envelope.capability_id.clone(),
            });
        }
        let (namespace, grant) = self.lookup_assert_scope(envelope)?;
        self.check_assertion_fences(&namespace, &grant, envelope, now_tick)?;
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        self.ensure_session_fence_capacity(&key)?;
        validate_continuity_payload(&namespace, &grant, &envelope.schema_ref, &envelope.packed_bytes)
    }

    /// Registers a bounded Continuity observer restricted strictly to `input.namespace_id`.
    pub fn subscribe_namespace(
        &mut self,
        input: ContinuityQueryInput<'_>,
    ) -> Result<Vec<FederatedNotification>, Box<ContinuityDenialReceipt>> {
        let (pattern_val, _parsed) = self.prepare_query(input, false)?;
        let observer = FederatedObserver {
            observer_node: input.peer_node.to_string(),
            facet_id: namespace_facet_id(NamespaceSession {
                namespace_id: input.namespace_id,
                owner_session: input.owner_session,
            }),
            pattern: pattern_val,
        };
        let notifications = self.federated.apply_observe(observer).map_err(|err| {
            Box::new(denial_from_err(
                DenialContext {
                    namespace_id: input.namespace_id,
                    origin_node: input.peer_node,
                },
                ContinuityError::FederatedFault(format!("{err}")),
            ))
        })?;
        debug_assert!(!input.namespace_id.is_empty());
        debug_assert!(!input.peer_node.is_empty());
        Ok(filter_namespace_notifications(input.namespace_id, notifications))
    }

    /// Executes a bounded read-only `onix.mesh.lens.v1` query isolated to `input.namespace_id`.
    pub fn query_lens(
        &mut self,
        input: ContinuityQueryInput<'_>,
    ) -> Result<Vec<crate::datum::RuntimeValue>, Box<ContinuityDenialReceipt>> {
        let (_pattern_val, parsed) = self.prepare_query(input, true)?;
        let ns_prefix = format!("{}::", input.namespace_id);
        let mut results = Vec::with_capacity(self.federated.assertions().len().min(MAX_FEDERATED_ASSERTIONS));
        for assertion in self.federated.assertions().values() {
            if assertion.facet_id.starts_with(&ns_prefix)
                && assertion.lease_expires_tick > input.now_tick
                && matches!(parsed.matches_value(&assertion.value), Ok((true, _)))
            {
                if results.len() >= MAX_FEDERATED_ASSERTIONS {
                    return Err(Box::new(denial_from_err(
                        DenialContext {
                            namespace_id: input.namespace_id,
                            origin_node: input.peer_node,
                        },
                        ContinuityError::FederatedFault(String::from("lens query result bound exceeded")),
                    )));
                }
                results.push(assertion.value.clone());
            }
        }
        results.sort();
        results.dedup();
        debug_assert!(results.len() <= MAX_FEDERATED_ASSERTIONS);
        debug_assert_eq!(self.logical_tick, input.now_tick);
        Ok(results)
    }

    /// Returns the number of active live assertions in `namespace_id`.
    pub fn active_assertion_count(&self, namespace_id: &str) -> u64 {
        let prefix = format!("{namespace_id}::");
        self.federated.assertions().values().filter(|a| a.facet_id.starts_with(&prefix)).count() as u64
    }

    /// Computes a deterministic canonical `blake3:` digest over active assertions, session fences,
    /// and revoked capabilities for multi-replica convergence verification.
    pub fn state_hash(&self) -> String {
        let assertions = self
            .federated
            .assertions()
            .values()
            .map(|a| {
                molten_preserves_core::build::record("assertion", vec![
                    molten_preserves_core::build::string(&a.origin_node),
                    molten_preserves_core::build::string(&a.facet_id),
                    molten_preserves_core::build::u64_value(a.lease_epoch),
                    molten_preserves_core::build::u64_value(a.lease_expires_tick),
                    molten_preserves_core::build::string(a.value.value_ref()),
                ])
            })
            .collect();
        let fences = self
            .session_fences
            .iter()
            .map(|((ns, node, sess), fence)| {
                molten_preserves_core::build::record("fence", vec![
                    molten_preserves_core::build::string(ns),
                    molten_preserves_core::build::string(node),
                    molten_preserves_core::build::string(sess),
                    molten_preserves_core::build::u64_value(fence.active_generation),
                    molten_preserves_core::build::u64_value(fence.fenced_through_generation.unwrap_or(0)),
                    molten_preserves_core::build::u64_value(fence.active_lease_epoch),
                    molten_preserves_core::build::u64_value(fence.fenced_through_lease_epoch.unwrap_or(0)),
                ])
            })
            .collect();
        let revoked = self.revoked_capabilities.iter().map(molten_preserves_core::build::string).collect();
        let state_value = molten_preserves_core::build::record("continuity-dataspace-state-v1", vec![
            molten_preserves_core::build::sequence(assertions),
            molten_preserves_core::build::sequence(fences),
            molten_preserves_core::build::sequence(revoked),
        ]);
        let digest = molten_preserves_core::identity::ContentRef::of_value(&state_value).into_string();
        debug_assert!(!digest.is_empty());
        debug_assert!(digest.starts_with("blake3:"));
        digest
    }

    pub(in crate::lineage) fn advance_tick(&mut self, now_tick: u64) -> Result<(), ContinuityError> {
        if now_tick < self.logical_tick {
            return Err(ContinuityError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;
        Ok(())
    }

    pub(in crate::lineage) fn ensure_session_fence_capacity(&self, key: &SessionKey) -> Result<(), ContinuityError> {
        if !self.session_fences.contains_key(key) && self.session_fences.len() >= MAX_CONTINUITY_SESSION_FENCES {
            return Err(ContinuityError::CapacityExceeded("session_fences"));
        }
        Ok(())
    }

    pub(in crate::lineage) fn upsert_session_fence(
        &mut self,
        key: SessionKey,
        fence: ContinuitySessionFence,
    ) -> Result<(), ContinuityError> {
        self.ensure_session_fence_capacity(&key)?;
        self.session_fences.insert(key, fence);
        Ok(())
    }

    pub(in crate::lineage) fn prepare_revoked_capability_slot(
        &mut self,
        capability_id: &str,
        now_tick: u64,
    ) -> Result<(), ContinuityError> {
        if self.revoked_capabilities.contains(capability_id) {
            return Ok(());
        }
        if self.revoked_capabilities.len() >= MAX_CONTINUITY_REVOKED_CAPABILITIES {
            let live_grant_caps: alloc::collections::BTreeSet<String> = self
                .grants
                .values()
                .filter(|g| g.expires_tick > now_tick)
                .map(|g| g.capability_id.clone())
                .collect();
            self.revoked_capabilities.retain(|cap| live_grant_caps.contains(cap));
        }
        if self.revoked_capabilities.len() >= MAX_CONTINUITY_REVOKED_CAPABILITIES {
            return Err(ContinuityError::CapacityExceeded("revoked_capabilities"));
        }
        Ok(())
    }

    pub(in crate::lineage) fn insert_revoked_capability(
        &mut self,
        capability_id: String,
    ) -> Result<(), ContinuityError> {
        if !self.revoked_capabilities.contains(&capability_id)
            && self.revoked_capabilities.len() >= MAX_CONTINUITY_REVOKED_CAPABILITIES
        {
            return Err(ContinuityError::CapacityExceeded("revoked_capabilities"));
        }
        self.revoked_capabilities.insert(capability_id);
        Ok(())
    }

    fn lookup_assert_scope(
        &self,
        envelope: &ContinuityAssertionEnvelope,
    ) -> Result<(ContinuityNamespaceDescriptor, ContinuityPeerGrant), ContinuityError> {
        let namespace = self
            .namespaces
            .get(&envelope.namespace_id)
            .cloned()
            .ok_or_else(|| ContinuityError::UnknownNamespace(envelope.namespace_id.clone()))?;
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        let grant = self.grants.get(&key).cloned().ok_or_else(|| ContinuityError::UnauthorizedNamespace {
            peer_node: envelope.origin_node.clone(),
            namespace_id: envelope.namespace_id.clone(),
            detail: "peer session holds no grant for namespace".to_string(),
        })?;
        Ok((namespace, grant))
    }

    fn prepare_query(
        &mut self,
        input: ContinuityQueryInput<'_>,
        is_lens: bool,
    ) -> Result<(crate::datum::RuntimeValue, crate::predicates::RuntimePattern), Box<ContinuityDenialReceipt>> {
        let ctx = DenialContext {
            namespace_id: input.namespace_id,
            origin_node: input.peer_node,
        };
        self.advance_tick(input.now_tick).map_err(|err| Box::new(denial_from_err(ctx, err)))?;
        let (namespace, grant) =
            self.lookup_query_scope(input, is_lens).map_err(|err| Box::new(denial_from_err(ctx, err)))?;
        super::helpers::validate_query_pattern(&namespace, &grant, input.pattern_bytes)
            .map_err(|err| Box::new(denial_from_err(ctx, err)))
    }

    fn lookup_query_scope(
        &self,
        input: ContinuityQueryInput<'_>,
        is_lens: bool,
    ) -> Result<(ContinuityNamespaceDescriptor, ContinuityPeerGrant), ContinuityError> {
        let namespace = self
            .namespaces
            .get(input.namespace_id)
            .cloned()
            .ok_or_else(|| ContinuityError::UnknownNamespace(input.namespace_id.to_string()))?;
        let key = (input.namespace_id.to_string(), input.peer_node.to_string(), input.owner_session.to_string());
        let grant = self.grants.get(&key).cloned().ok_or_else(|| ContinuityError::UnauthorizedNamespace {
            peer_node: input.peer_node.to_string(),
            namespace_id: input.namespace_id.to_string(),
            detail: "session holds no grant for namespace".to_string(),
        })?;
        let has_perm = if is_lens {
            grant.can_query_lens
        } else {
            grant.can_observe
        };
        if !has_perm || grant.expires_tick <= input.now_tick {
            return Err(ContinuityError::UnauthorizedNamespace {
                peer_node: input.peer_node.to_string(),
                namespace_id: input.namespace_id.to_string(),
                detail: "grant expired or lacks observe/lens permission".to_string(),
            });
        }
        debug_assert!(has_perm);
        debug_assert!(grant.expires_tick > input.now_tick);
        Ok((namespace, grant))
    }
}
