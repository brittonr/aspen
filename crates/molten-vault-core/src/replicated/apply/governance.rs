//! Principal/grant revocation and offline break-glass recording handlers for [`VaultStateMachine`].

use super::super::MAX_BREAK_GLASS_RECEIPTS;
use super::super::MAX_REVOKED_PRINCIPALS;
use super::super::OfflineBreakGlassReceipt;
use super::super::PrincipalRevocation;
use super::super::VaultApplyOutcome;
use super::super::VaultStateMachine;
use super::super::validate_principal_label;

pub(super) struct RevokePrincipalParams {
    pub(super) log_index: u64,
    pub(super) term: u64,
    pub(super) principal: alloc::string::String,
    pub(super) grant_id: Option<alloc::string::String>,
    pub(super) actor: alloc::string::String,
    pub(super) reason: alloc::string::String,
    pub(super) now_ms: u64,
}

impl VaultStateMachine {
    pub(super) fn apply_revoke_principal(
        &mut self,
        params: RevokePrincipalParams,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        let RevokePrincipalParams {
            log_index,
            term,
            principal,
            grant_id,
            actor,
            reason,
            now_ms,
        } = params;
        validate_principal_label(&principal)?;
        crate::identity::validate_actor(&actor)?;
        crate::identity::validate_reason(&reason)?;
        if let Some(ref gid) = grant_id {
            validate_principal_label(gid)?;
        }

        let record = PrincipalRevocation {
            principal: principal.clone(),
            grant_id: grant_id.clone(),
            actor: actor.clone(),
            reason: reason.clone(),
            revoked_ms: now_ms,
            revoked_at_index: log_index,
            revoked_at_term: term,
        };
        if let Some(gid) = grant_id {
            if !self.revoked_grants.contains_key(&gid) && self.revoked_grants.len() >= MAX_REVOKED_PRINCIPALS {
                return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                    "revoked_grants reached maximum capacity of {MAX_REVOKED_PRINCIPALS}"
                )));
            }
            self.revoked_grants.insert(gid, record.clone());
        } else {
            if !self.revoked_principals.contains_key(&principal)
                && self.revoked_principals.len() >= MAX_REVOKED_PRINCIPALS
            {
                return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                    "revoked_principals reached maximum capacity of {MAX_REVOKED_PRINCIPALS}"
                )));
            }
            self.revoked_principals.insert(principal.clone(), record.clone());
        }
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RevokePrincipal,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: None,
            machine: Some(principal),
            unit: None,
            actor: Some(actor),
        });
        Ok(VaultApplyOutcome::PrincipalRevoked(record))
    }

    pub(super) fn apply_record_break_glass(
        &mut self,
        receipt: OfflineBreakGlassReceipt,
    ) -> core::result::Result<VaultApplyOutcome, crate::identity::SecretError> {
        receipt.validate(&self.custody_policy)?;
        if self.break_glass_receipts.iter().any(|existing| existing.receipt_id == receipt.receipt_id) {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "duplicate offline break-glass receipt `{}`",
                receipt.receipt_id
            )));
        }
        if self.break_glass_receipts.len() >= MAX_BREAK_GLASS_RECEIPTS {
            let _evicted = self.break_glass_receipts.remove(0);
        }
        let receipt_id = receipt.receipt_id.clone();
        let actor = receipt.actor.clone();
        let recovered_ms = receipt.recovered_ms;
        self.mandatory_kek_rotation_required = true;
        self.break_glass_receipts.push(receipt);
        self.catalog.bump_rv();
        self.catalog.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: recovered_ms,
            action: crate::journal::SecretAuditAction::OfflineBreakGlass,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: Some(self.kek_epoch),
            machine: None,
            unit: None,
            actor: Some(actor),
        });
        Ok(VaultApplyOutcome::BreakGlassRecorded {
            receipt_id,
            mandatory_kek_rotation_required: true,
        })
    }
}
