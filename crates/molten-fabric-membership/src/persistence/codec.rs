//! Versioned canonical Preserves storage projection for the existing assignment owner.

mod encoding;
#[path = "codec/reconciliation.rs"]
mod settle;

pub(super) use self::encoding::*;
pub(super) use self::settle::*;

type Value = preserves::IOValue;
const MAX_RECORD_BYTES: usize = 4 * 1024 * 1024;
const ASSIGNMENT_RECORD: &str = "fabric-role-assignment-state-v1";

#[derive(Debug, Clone)]
pub(super) struct AssignmentRecord {
    pub assignment: crate::RoleAssignment,
    pending: Option<(crate::AssignmentTransition, String)>,
}

/// One owner state change: its result, the new assignment record bytes, and the quarantine
/// reconciliation record (with its bytes) when the change enters `Quarantined`.
pub(super) struct Resolution<T> {
    pub value: T,
    pub bytes: Vec<u8>,
    pub reconciliation: Option<(crate::QuarantineReconciliation, Vec<u8>)>,
}

impl AssignmentRecord {
    pub fn propose(proposal: &crate::AssignmentProposal) -> molten_transport_fabric::fabric::BoundaryResult<Self> {
        let assignment =
            crate::propose_assignment(proposal).map_err(|issues| invalid(format!("invalid proposal: {issues:?}")))?;
        Ok(Self {
            assignment,
            pending: None,
        })
    }

    pub fn current(&self) -> molten_transport_fabric::fabric::BoundaryResult<crate::CurrentAssignment> {
        if self.pending.is_some() {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                "assignment has unresolved intent; role effects must not be replayed",
            ));
        }
        Ok(crate::CurrentAssignment {
            assignment_ref: molten_preserves_shell::canonical_hash(&assignment_value(&self.assignment))
                .map_err(molten_transport_fabric::fabric::BoundaryError::from)?,
            assignment: self.assignment.clone(),
        })
    }

    pub fn prepare(
        &mut self,
        expected: &crate::RoleAssignment,
        transition: &crate::AssignmentTransition,
    ) -> molten_transport_fabric::fabric::BoundaryResult<(String, Vec<u8>)> {
        if self.pending.is_some() {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                "assignment intent already pending; reconciliation required",
            ));
        }
        if &self.assignment != expected {
            return Err(molten_transport_fabric::fabric::BoundaryError::storage(
                "stale expected assignment; intent cannot overwrite current state",
            ));
        }
        validate_transition(expected, transition)?;
        let intent_ref = intent_reference(expected, transition)?;
        let bytes = encode_state(&self.assignment, Some((transition, &intent_ref)))?;
        self.pending = Some((transition.clone(), intent_ref.clone()));
        Ok((intent_ref, bytes))
    }

    pub fn finish(
        &mut self,
        transition: &crate::AssignmentTransition,
        intent_ref: &str,
        effect_ref: Option<&str>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Resolution<String>> {
        let Some((pending, expected_intent)) = &self.pending else {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain("commit has no pending intent"));
        };
        if pending != transition || expected_intent != intent_ref {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                "commit does not match exact pending assignment intent",
            ));
        }
        validate_transition(&self.assignment, transition)?;
        let needs_effect = transition.kind.has_role_effect();
        if needs_effect != effect_ref.is_some() || effect_ref.is_some_and(|value| !valid_ref(value)) {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                "assignment commit lacks exact role-effect evidence",
            ));
        }
        let value = molten_preserves_shell::record("fabric-assignment-owner-commit-v1", vec![
            molten_preserves_shell::string(intent_ref),
            molten_preserves_shell::sequence(effect_ref.into_iter().map(molten_preserves_shell::string).collect()),
            assignment_value(&transition.next),
        ]);
        let commit_ref = molten_preserves_shell::canonical_hash(&value)
            .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
        let bytes = encode_state(&transition.next, None)?;
        // A committed quarantine records its observed quarantine role effect as reconciliation.
        let reconciliation = match (transition.kind, effect_ref) {
            (crate::AssignmentCommandKind::Quarantine, Some(effect_ref)) => Some(quarantine_reconciliation(
                &transition.next,
                crate::QuarantineReconciliationBasis::CommittedEffect {
                    intent_ref: intent_ref.to_string(),
                },
                effect_ref,
            )?),
            _ => None,
        };
        self.assignment = transition.next.clone();
        self.pending = None;
        debug_assert!(!commit_ref.is_empty());
        debug_assert!(!bytes.is_empty());
        Ok(Resolution {
            value: commit_ref,
            bytes,
            reconciliation,
        })
    }

    /// The unresolved intent, if any, for recovery inspection.
    pub fn pending_intent(
        &self,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Option<crate::PendingAssignmentIntent>> {
        let Some((transition, intent_ref)) = &self.pending else {
            return Ok(None);
        };
        Ok(Some(crate::PendingAssignmentIntent {
            committed_ref: molten_preserves_shell::canonical_hash(&assignment_value(&self.assignment))
                .map_err(molten_transport_fabric::fabric::BoundaryError::from)?,
            committed: self.assignment.clone(),
            transition: transition.clone(),
            intent_ref: intent_ref.clone(),
        }))
    }

    /// Clears the exact pending intent when its role effect definitely never executed: the
    /// persisted transition has no role effect, or the lifecycle port observes non-execution for
    /// this exact intent.
    pub fn abort(
        &mut self,
        intent_ref: &str,
        lifecycle: &mut dyn crate::ExtensionRoleLifecyclePort,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Resolution<crate::CurrentAssignment>> {
        let transition = self.exact_pending(intent_ref)?;
        if transition.kind.has_role_effect() {
            match lifecycle.observe_intent(&transition, intent_ref) {
                crate::RoleEffectObservation::NotExecuted(evidence)
                    if evidence_binds(&evidence, &transition, intent_ref) => {}
                _ => {
                    return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                        "role lifecycle port observed no definite non-execution for this exact intent; \
                         reconcile the pending intent instead",
                    ));
                }
            }
        }
        let bytes = encode_state(&self.assignment, None)?;
        self.pending = None;
        debug_assert!(self.pending.is_none());
        debug_assert!(!bytes.is_empty());
        Ok(Resolution {
            value: self.current()?,
            bytes,
            reconciliation: None,
        })
    }

    /// Resolves the exact pending intent whose role effect may have happened.
    pub fn reconcile(
        &mut self,
        intent_ref: &str,
        reconciliation: crate::PendingIntentReconciliation<'_>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Resolution<crate::ReconciledAssignment>> {
        let transition = self.exact_pending(intent_ref)?;
        let resolution = match reconciliation {
            crate::PendingIntentReconciliation::ConfirmObservedEffect { lifecycle } => {
                let effect_ref = match lifecycle.observe_intent(&transition, intent_ref) {
                    crate::RoleEffectObservation::Executed(evidence)
                        if transition.kind.has_role_effect() && evidence_binds(&evidence, &transition, intent_ref) =>
                    {
                        evidence.evidence_ref
                    }
                    _ => {
                        return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                            "role lifecycle port did not observe this exact intent's effect as executed",
                        ));
                    }
                };
                self.finish(&transition, intent_ref, Some(effect_ref.as_str()))?
            }
            crate::PendingIntentReconciliation::QuarantineUncertain { authority } => {
                let basis = crate::QuarantineReconciliationBasis::ReconciledIntent {
                    intent_ref: intent_ref.to_string(),
                };
                let authorization_ref = authorize(authority, &self.assignment, basis.clone())?;
                let command = crate::AssignmentCommand {
                    kind: crate::AssignmentCommandKind::Quarantine,
                    assignment_id: self.assignment.assignment_id.clone(),
                    service_generation: self.assignment.service_generation,
                    assignment_epoch: self.assignment.assignment_epoch,
                    fencing_token: self.assignment.fencing_token,
                    transition_ref: quarantine_transition_ref(intent_ref)?,
                    uncertain_old_owner: !self.assignment.uncertain_old_owner,
                };
                let quarantine = crate::apply_assignment_command(&self.assignment, &command)
                    .map_err(|issues| invalid(format!("invalid quarantine reconciliation: {issues:?}")))?;
                let record = quarantine_reconciliation(&quarantine.next, basis, &authorization_ref)?;
                let bytes = encode_state(&quarantine.next, None)?;
                self.assignment = quarantine.next;
                self.pending = None;
                Resolution {
                    value: record.0.reconcile_ref.clone(),
                    bytes,
                    reconciliation: Some(record),
                }
            }
        };
        debug_assert!(self.pending.is_none());
        debug_assert!(!resolution.bytes.is_empty());
        Ok(Resolution {
            value: crate::ReconciledAssignment {
                reconcile_ref: resolution.value,
                current: self.current()?,
            },
            bytes: resolution.bytes,
            reconciliation: resolution.reconciliation,
        })
    }

    /// Builds the reconciliation record for a `Quarantined` assignment written before such records
    /// existed, citing the quarantine authority's authorization of its exact quarantine transition.
    /// The caller must already know no record exists.
    pub fn legacy_reconciliation(
        &self,
        authority: &mut dyn crate::QuarantineAuthorityPort,
    ) -> molten_transport_fabric::fabric::BoundaryResult<(crate::QuarantineReconciliation, Vec<u8>)> {
        if self.pending.is_some() {
            return Err(molten_transport_fabric::fabric::BoundaryError::uncertain(
                "assignment has a pending intent; reconcile it instead of migrating",
            ));
        }
        if self.assignment.state != crate::AssignmentState::Quarantined {
            return Err(molten_transport_fabric::fabric::BoundaryError::storage(
                "only a quarantined assignment can be migrated",
            ));
        }
        let transition_ref = self
            .assignment
            .transition_refs
            .last()
            .ok_or_else(|| invalid("quarantined assignment lacks its quarantine transition ref"))?
            .clone();
        let basis = crate::QuarantineReconciliationBasis::LegacyRecord { transition_ref };
        let authorization_ref = authorize(authority, &self.assignment, basis.clone())?;
        debug_assert!(self.pending.is_none());
        debug_assert_eq!(self.assignment.state, crate::AssignmentState::Quarantined);
        quarantine_reconciliation(&self.assignment, basis, &authorization_ref)
    }

    fn exact_pending(
        &self,
        intent_ref: &str,
    ) -> molten_transport_fabric::fabric::BoundaryResult<crate::AssignmentTransition> {
        match &self.pending {
            Some((transition, expected)) if expected == intent_ref => Ok(transition.clone()),
            Some(_) => Err(molten_transport_fabric::fabric::BoundaryError::storage(
                "recovery does not name the exact pending assignment intent",
            )),
            None => Err(molten_transport_fabric::fabric::BoundaryError::storage(
                "assignment has no pending intent to recover",
            )),
        }
    }
}
