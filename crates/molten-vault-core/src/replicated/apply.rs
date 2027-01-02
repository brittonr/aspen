//! Transactional Raft command application for [`CatalogStateMachine`].

mod governance;

/// Monotonic Raft log coordinates `(log_index, term)` for
/// [`super::CatalogStateMachine::apply_committed`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RaftLogPosition {
    pub log_index: u64,
    pub term: u64,
}

struct RotateKekInput {
    new_kek_epoch: u64,
    new_kek_commitment_blake3: alloc::string::String,
    actor: alloc::string::String,
    reason: alloc::string::String,
    now_ms: u64,
}

impl super::CatalogStateMachine {
    /// Deterministically apply one Raft-committed command at `pos`.
    ///
    /// Enforces strict monotonic `(term, log_index)` fencing and transactional state mutation: if
    /// command validation or application fails, `self` is left completely unchanged.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on stale term/index, invalid command fields,
    /// policy violation, or capacity overflow.
    pub fn apply_committed(
        &mut self,
        pos: RaftLogPosition,
        cmd: super::CatalogLogCommand,
    ) -> core::result::Result<super::CatalogApplyOutcome, crate::identity::SecretError> {
        let RaftLogPosition { log_index, term } = pos;
        if log_index == 0 {
            return Err(crate::identity::SecretError::validation("Raft log_index must be >= 1"));
        }
        if term == 0 {
            return Err(crate::identity::SecretError::validation("Raft term must be >= 1"));
        }
        if term < self.last_applied_term {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "stale Raft term {term} < last_applied_term {}",
                self.last_applied_term
            )));
        }
        if log_index <= self.last_applied_index {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "stale or duplicate Raft log_index {log_index} <= last_applied_index {}",
                self.last_applied_index
            )));
        }

        let mut candidate = self.clone();
        let outcome = candidate.apply_command_inner(pos, cmd)?;
        candidate.last_applied_index = log_index;
        candidate.last_applied_term = term;
        *self = candidate;
        debug_assert_eq!(self.last_applied_index, log_index);
        debug_assert_eq!(self.last_applied_term, term);
        Ok(outcome)
    }

    fn apply_command_inner(
        &mut self,
        pos: RaftLogPosition,
        cmd: super::CatalogLogCommand,
    ) -> core::result::Result<super::CatalogApplyOutcome, crate::identity::SecretError> {
        match cmd {
            super::CatalogLogCommand::PutSecret {
                id,
                envelope,
                acl,
                actor,
                now_ms,
            } => {
                let note = self.catalog.put_or_rotate(crate::ledger::PutSecretInput {
                    id,
                    envelope,
                    acl,
                    actor: &actor,
                    now_ms,
                })?;
                Ok(super::CatalogApplyOutcome::SecretPut(note))
            }
            super::CatalogLogCommand::RotateKek {
                new_kek_epoch,
                new_kek_commitment_blake3,
                actor,
                reason,
                now_ms,
            } => self.apply_rotate_kek(RotateKekInput {
                new_kek_epoch,
                new_kek_commitment_blake3,
                actor,
                reason,
                now_ms,
            }),
            super::CatalogLogCommand::RevokePrincipal {
                principal,
                grant_id,
                actor,
                reason,
                now_ms,
            } => governance::revoke_principal(self, governance::RevokePrincipalParams {
                log_index: pos.log_index,
                term: pos.term,
                principal,
                grant_id,
                actor,
                reason,
                now_ms,
            }),
            super::CatalogLogCommand::RecordBreakGlass { receipt } => governance::record_break_glass(self, receipt),
            super::CatalogLogCommand::RegisterCustodianShare {
                custodian_id,
                share_index,
                kek_epoch,
                commitment_blake3,
                actor,
                now_ms,
            } => self.apply_register_custodian_share(super::RegisteredCustodianShare {
                custodian_id,
                share_index,
                kek_epoch,
                commitment_blake3,
                registered_by: actor,
                registered_ms: now_ms,
            }),
        }
    }

    fn apply_rotate_kek(
        &mut self,
        input: RotateKekInput,
    ) -> core::result::Result<super::CatalogApplyOutcome, crate::identity::SecretError> {
        let RotateKekInput {
            new_kek_epoch,
            new_kek_commitment_blake3,
            actor,
            reason,
            now_ms,
        } = input;
        crate::identity::validate_actor(&actor)?;
        crate::identity::validate_reason(&reason)?;
        super::validate_commitment_hex(
            &new_kek_commitment_blake3,
            crate::identity::FieldName("new_kek_commitment_blake3"),
        )?;
        if new_kek_epoch <= self.kek_epoch {
            return Err(crate::identity::SecretError::VersionMismatch {
                expected: self.kek_epoch.saturating_add(1),
                provided: new_kek_epoch,
            });
        }
        if let Some(current) = &self.kek_commitment_blake3
            && crate::identity::encoding::ct_eq_str([current, &new_kek_commitment_blake3])
        {
            return Err(crate::identity::SecretError::validation(
                "RotateKek requires a new KEK commitment distinct from the active commitment",
            ));
        }
        if self.mandatory_kek_rotation_required
            && let Some(last_bg) = self.break_glass_receipts.last()
            && crate::identity::encoding::ct_eq_str([
                &last_bg.recovered_kek_commitment_blake3,
                &new_kek_commitment_blake3,
            ])
        {
            return Err(crate::identity::SecretError::validation(
                "post-break-glass RotateKek must replace the recovered KEK with a fresh KEK commitment",
            ));
        }

        let is_cleared_break_glass_flag = self.mandatory_kek_rotation_required;
        self.kek_epoch = new_kek_epoch;
        self.kek_commitment_blake3 = Some(new_kek_commitment_blake3.clone());
        self.mandatory_kek_rotation_required = false;
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RotateKek,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: Some(new_kek_epoch),
            machine: None,
            unit: None,
            actor: Some(actor),
        });
        debug_assert_eq!(self.kek_epoch, new_kek_epoch);
        debug_assert!(!self.mandatory_kek_rotation_required);
        Ok(super::CatalogApplyOutcome::KekRotated {
            kek_epoch: new_kek_epoch,
            kek_commitment_blake3: new_kek_commitment_blake3,
            cleared_break_glass_flag: is_cleared_break_glass_flag,
        })
    }

    fn apply_register_custodian_share(
        &mut self,
        entry: super::RegisteredCustodianShare,
    ) -> core::result::Result<super::CatalogApplyOutcome, crate::identity::SecretError> {
        entry.validate(&self.custody_policy)?;
        for (other_custodian, existing) in &self.custodian_shares {
            if other_custodian != &entry.custodian_id
                && existing.kek_epoch == entry.kek_epoch
                && existing.share_index == entry.share_index
            {
                return Err(crate::identity::SecretError::validation(alloc::format!(
                    "share_index {} for KEK epoch {} is already registered to `{other_custodian}`",
                    entry.share_index,
                    entry.kek_epoch,
                )));
            }
        }
        let kek_epoch = entry.kek_epoch;
        let now_ms = entry.registered_ms;
        let actor = entry.registered_by.clone();
        self.custodian_shares.insert(entry.custodian_id.clone(), entry.clone());
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RegisterCustodianShare,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: Some(kek_epoch),
            machine: None,
            unit: None,
            actor: Some(actor),
        });
        debug_assert!(self.custodian_shares.contains_key(&entry.custodian_id));
        debug_assert_eq!(kek_epoch, entry.kek_epoch);
        Ok(super::CatalogApplyOutcome::CustodianShareRegistered(entry))
    }
}
