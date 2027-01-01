//! Reconnect-before-expiry session-generation handoff for federated dataspace facets
//! (`#![no_std]` + `alloc`).
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::faults::*;
use super::machine::*;
use super::model::*;
use super::tenure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Deterministic outcome of a reconnect-before-expiry session generation handoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetHandoffReport {
    pub turn_cause: crate::journal::causality::RuntimeTurnCause,
    pub origin_node: String,
    pub facet_id: String,
    pub previous_generation: u64,
    pub new_generation: u64,
    pub retracted_stale_keys: Vec<FederatedAssertionKey>,
    pub admitted_count: usize,
    pub notifications: Vec<FederatedNotification>,
}

impl FederatedDataspaceState {
    /// Reconnect-before-expiry session handoff on `(origin_node, facet_id)`.
    ///
    /// Atomically fences `..new_generation`, retracts every old-generation assertion not refreshed
    /// by `replacement_assertions`, and admits the replacement set at `new_generation` in one
    /// deterministic turn without ghost assertions.
    pub fn handoff_facet_session(
        &mut self,
        origin_node: &str,
        facet_id: &str,
        new_generation: u64,
        replacement_assertions: Vec<FederatedAssertion>,
    ) -> Result<FacetHandoffReport, FederatedDataspaceError> {
        let existing_fence =
            self.validate_handoff_request(origin_node, facet_id, new_generation, &replacement_assertions)?;
        let facet_key = (origin_node.to_owned(), facet_id.to_owned());
        let stale_keys = self.collect_stale_handoff_keys(origin_node, facet_id, &replacement_assertions);

        let mut removed = Vec::with_capacity(stale_keys.len());
        for key in &stale_keys {
            if let Some(assertion) = self.assertions.remove(key) {
                removed.push(assertion);
            }
        }

        // Advance fence before admitting replacements so old-generation frames are dropped immediately.
        self.facet_sessions.insert(facet_key, FacetSessionFence {
            active_generation: new_generation,
            fenced_through_generation: Some(new_generation.saturating_sub(1)),
        });

        let mut notifications = self.notify_disappeared(&removed, RetractionReason::PeerSessionDisconnected);
        let mut admitted_count = 0usize;
        for replacement in replacement_assertions {
            let mut notes = self.apply_assert(replacement)?;
            admitted_count = admitted_count.saturating_add(1);
            notifications.append(&mut notes);
        }

        Ok(FacetHandoffReport {
            turn_cause: crate::journal::causality::RuntimeTurnCause::Cleanup,
            origin_node: origin_node.to_owned(),
            facet_id: facet_id.to_owned(),
            previous_generation: existing_fence.active_generation,
            new_generation,
            retracted_stale_keys: stale_keys,
            admitted_count,
            notifications,
        })
    }

    fn validate_handoff_request(
        &self,
        origin_node: &str,
        facet_id: &str,
        new_generation: u64,
        replacement_assertions: &[FederatedAssertion],
    ) -> Result<FacetSessionFence, FederatedDataspaceError> {
        check_token("origin_node", origin_node)?;
        check_token("facet_id", facet_id)?;
        let facet_key = (origin_node.to_owned(), facet_id.to_owned());
        let existing_fence = self.facet_sessions.get(&facet_key).copied().unwrap_or_default();
        let min_required = existing_fence.active_generation.max(existing_fence.fenced_through_generation.unwrap_or(0));
        if new_generation <= min_required {
            return Err(FederatedDataspaceError::InvalidSessionHandoff {
                origin_node: origin_node.to_owned(),
                facet_id: facet_id.to_owned(),
                current_generation: min_required,
                presented_generation: new_generation,
            });
        }
        if let Some(retracted_through) = self.peer_retracted_through_epoch(origin_node)
            && new_generation <= retracted_through
        {
            return Err(FederatedDataspaceError::StaleLeaseEpoch {
                origin_node: origin_node.to_owned(),
                min_epoch: retracted_through.saturating_add(1),
                presented_epoch: new_generation,
            });
        }
        for candidate in replacement_assertions {
            if candidate.origin_node != origin_node
                || candidate.facet_id != facet_id
                || candidate.lease_epoch != new_generation
            {
                return Err(FederatedDataspaceError::InvalidSessionHandoff {
                    origin_node: origin_node.to_owned(),
                    facet_id: facet_id.to_owned(),
                    current_generation: new_generation,
                    presented_generation: candidate.lease_epoch,
                });
            }
            if candidate.lease_expires_tick <= self.logical_tick {
                return Err(FederatedDataspaceError::LeaseAlreadyExpired {
                    now_tick: self.logical_tick,
                    lease_expires_tick: candidate.lease_expires_tick,
                });
            }
            self.check_tombstones(candidate)?;
        }
        Ok(existing_fence)
    }

    fn collect_stale_handoff_keys(
        &self,
        origin_node: &str,
        facet_id: &str,
        replacement_assertions: &[FederatedAssertion],
    ) -> Vec<FederatedAssertionKey> {
        let replacement_value_refs: alloc::collections::BTreeSet<String> =
            replacement_assertions.iter().map(|a| a.value.value_ref().to_owned()).collect();
        self.assertions
            .iter()
            .filter(|(k, _)| {
                k.origin_node == origin_node && k.facet_id == facet_id && !replacement_value_refs.contains(&k.value_ref)
            })
            .map(|(k, _)| k.clone())
            .collect()
    }
}
