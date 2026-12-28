//! Transactional Raft command application for [`VaultStateMachine`].

mod governance;

use governance::RevokePrincipalParams;

use super::RegisteredCustodianShare;
use super::VaultApplyOutcome;
use super::VaultLogCommand;
use super::VaultStateMachine;
use super::validate_commitment_hex;

impl VaultStateMachine {
    /// Deterministically apply one Raft-committed command at `(log_index, term)`.
    ///
    /// Enforces strict monotonic `(term, log_index)` fencing and transactional state mutation: if
    /// command validation or application fails, `self` is left completely unchanged.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on stale term/index, invalid command fields,
    /// policy violation, or capacity overflow.
    pub fn apply_committed(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VaultLogCommand,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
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
        let outcome = candidate.apply_command_inner(log_index, term, cmd)?;
        candidate.last_applied_index = log_index;
        candidate.last_applied_term = term;
        *self = candidate;
        Ok(outcome)
    }

    fn apply_command_inner(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VaultLogCommand,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        match cmd {
            VaultLogCommand::PutSecret {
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
                Ok(VaultApplyOutcome::SecretPut(note))
            }
            VaultLogCommand::RotateKek {
                new_kek_epoch,
                new_kek_commitment_blake3,
                actor,
                reason,
                now_ms,
            } => self.apply_rotate_kek(new_kek_epoch, new_kek_commitment_blake3, actor, reason, now_ms),
            VaultLogCommand::RevokePrincipal {
                principal,
                grant_id,
                actor,
                reason,
                now_ms,
            } => self.apply_revoke_principal(RevokePrincipalParams {
                log_index,
                term,
                principal,
                grant_id,
                actor,
                reason,
                now_ms,
            }),
            VaultLogCommand::RecordBreakGlass { receipt } => self.apply_record_break_glass(receipt),
            VaultLogCommand::RegisterCustodianShare {
                custodian_id,
                share_index,
                kek_epoch,
                commitment_blake3,
                actor,
                now_ms,
            } => self.apply_register_custodian_share(
                custodian_id,
                share_index,
                kek_epoch,
                commitment_blake3,
                actor,
                now_ms,
            ),
        }
    }

    fn apply_rotate_kek(
        &mut self,
        new_kek_epoch: u64,
        new_kek_commitment_blake3: alloc::string::String,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        crate::identity::validate_actor(&actor)?;
        crate::identity::validate_reason(&reason)?;
        validate_commitment_hex(&new_kek_commitment_blake3, "new_kek_commitment_blake3")?;
        if new_kek_epoch <= self.kek_epoch {
            return Err(crate::identity::SecretError::VersionMismatch {
                expected: self.kek_epoch.saturating_add(1),
                provided: new_kek_epoch,
            });
        }
        if let Some(current) = &self.kek_commitment_blake3
            && crate::identity::encoding::ct_eq_str(current, &new_kek_commitment_blake3)
        {
            return Err(crate::identity::SecretError::validation(
                "RotateKek requires a new KEK commitment distinct from the active commitment",
            ));
        }
        if self.mandatory_kek_rotation_required
            && let Some(last_bg) = self.break_glass_receipts.last()
            && crate::identity::encoding::ct_eq_str(
                &last_bg.recovered_kek_commitment_blake3,
                &new_kek_commitment_blake3,
            )
        {
            return Err(crate::identity::SecretError::validation(
                "post-break-glass RotateKek must replace the recovered KEK with a fresh KEK commitment",
            ));
        }

        let cleared_break_glass_flag = self.mandatory_kek_rotation_required;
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
        Ok(VaultApplyOutcome::KekRotated {
            kek_epoch: new_kek_epoch,
            kek_commitment_blake3: new_kek_commitment_blake3,
            cleared_break_glass_flag,
        })
    }

    fn apply_register_custodian_share(
        &mut self,
        custodian_id: alloc::string::String,
        share_index: u8,
        kek_epoch: u64,
        commitment_blake3: alloc::string::String,
        actor: alloc::string::String,
        now_ms: u64,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        let entry = RegisteredCustodianShare {
            custodian_id: custodian_id.clone(),
            share_index,
            kek_epoch,
            commitment_blake3,
            registered_by: actor.clone(),
            registered_ms: now_ms,
        };
        entry.validate(&self.custody_policy)?;
        for (other_custodian, existing) in &self.custodian_shares {
            if other_custodian != &custodian_id
                && existing.kek_epoch == kek_epoch
                && existing.share_index == share_index
            {
                return Err(crate::identity::SecretError::validation(alloc::format!(
                    "share_index {share_index} for KEK epoch {kek_epoch} is already registered to `{other_custodian}`"
                )));
            }
        }
        self.custodian_shares.insert(custodian_id, entry.clone());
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
        Ok(VaultApplyOutcome::CustodianShareRegistered(entry))
    }
}
