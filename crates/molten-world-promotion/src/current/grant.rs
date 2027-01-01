//! Parsing of a signed grant document into the typed grant its signature covers.

use molten_core::world_promotion::*;

impl super::SignedPromotionAuthority {
    /// The typed grant this document names. The action must be known and exactly its target
    /// fields must be present.
    pub fn grant(&self) -> molten_node_host::error::Result<WorldPromotionGrant> {
        if self.generation == 0 {
            return Err(molten_node_host::error::Failure::invalid_harness("promotion authority is incomplete"));
        }
        let action = WorldPromotionGrantAction::parse(&self.action).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("promotion authority action is unsupported")
        })?;
        Ok(WorldPromotionGrant {
            branch_id: molten_core::world_head::WorldBranchId::new(self.branch_id.clone()).map_err(|error| {
                molten_node_host::error::Failure::invalid_harness(format!("invalid branch id: {error}"))
            })?,
            authority_ref: WorldPromotionAuthorityRef::new(self.authority_ref.clone()).map_err(reference_error)?,
            policy_ref: molten_core::world_head::WorldHeadPolicyRef::new(self.policy_ref.clone()).map_err(|error| {
                molten_node_host::error::Failure::invalid_harness(format!("invalid policy ref: {error:?}"))
            })?,
            generation: self.generation,
            admitted: self.admitted,
            target: self.target(action)?,
            nonce: WorldPromotionGrantNonce::new(self.nonce.clone()).map_err(reference_error)?,
            expires_at: self.expires_at,
        })
    }

    fn target(&self, action: WorldPromotionGrantAction) -> molten_node_host::error::Result<WorldPromotionGrantTarget> {
        let fields = (self.candidate_head.as_deref(), self.reservation_ref.as_deref(), self.attempt_ref.as_deref());
        let target = match (action, fields) {
            (WorldPromotionGrantAction::Promote, (Some(candidate_head), None, None)) => {
                WorldPromotionGrantTarget::Promote {
                    candidate_head: molten_core::world_commit::WorldCommitRef::new(candidate_head.to_string())
                        .map_err(|error| {
                            molten_node_host::error::Failure::invalid_harness(format!(
                                "invalid candidate head: {error:?}"
                            ))
                        })?,
                }
            }
            (WorldPromotionGrantAction::DenyReservation, (None, Some(reservation_ref), None)) => {
                WorldPromotionGrantTarget::DenyReservation {
                    reservation_ref: reservation(reservation_ref)?,
                }
            }
            (WorldPromotionGrantAction::PlanRetry, (None, Some(reservation_ref), Some(attempt_ref))) => {
                WorldPromotionGrantTarget::PlanRetry {
                    reservation_ref: reservation(reservation_ref)?,
                    attempt_ref: attempt(attempt_ref)?,
                }
            }
            (WorldPromotionGrantAction::AbandonUncertain, (None, Some(reservation_ref), Some(attempt_ref))) => {
                WorldPromotionGrantTarget::AbandonUncertain {
                    reservation_ref: reservation(reservation_ref)?,
                    attempt_ref: attempt(attempt_ref)?,
                }
            }
            _ => {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "promotion authority target fields do not match its action",
                ));
            }
        };
        Ok(target)
    }
}

fn reservation(value: &str) -> molten_node_host::error::Result<WorldReleaseReservationRef> {
    WorldReleaseReservationRef::new(value.to_string()).map_err(reference_error)
}

fn attempt(value: &str) -> molten_node_host::error::Result<WorldReleaseAttemptRef> {
    WorldReleaseAttemptRef::new(value.to_string()).map_err(reference_error)
}

fn reference_error(error: WorldPromotionReferenceError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("invalid promotion authority reference: {error:?}"))
}
