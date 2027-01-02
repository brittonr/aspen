//! Principal/grant revocation and offline break-glass recording handlers for
//! [`CatalogStateMachine`].

pub(super) struct RevokePrincipalParams {
    pub(super) log_index: u64,
    pub(super) term: u64,
    pub(super) principal: alloc::string::String,
    pub(super) grant_id: Option<alloc::string::String>,
    pub(super) actor: alloc::string::String,
    pub(super) reason: alloc::string::String,
    pub(super) now_ms: u64,
}

pub(super) fn revoke_principal(
    machine: &mut super::super::CatalogStateMachine,
    params: RevokePrincipalParams,
) -> core::result::Result<super::super::CatalogApplyOutcome, crate::identity::SecretError> {
    let RevokePrincipalParams {
        log_index,
        term,
        principal,
        grant_id,
        actor,
        reason,
        now_ms,
    } = params;
    super::super::validate_principal_label(&principal)?;
    crate::identity::validate_actor(&actor)?;
    crate::identity::validate_reason(&reason)?;
    if let Some(ref gid) = grant_id {
        super::super::validate_principal_label(gid)?;
    }

    let record = super::super::PrincipalRevocation {
        principal: principal.clone(),
        grant_id: grant_id.clone(),
        actor: actor.clone(),
        reason: reason.clone(),
        revoked_ms: now_ms,
        revoked_at_index: log_index,
        revoked_at_term: term,
    };
    if let Some(gid) = grant_id {
        if !machine.revoked_grants.contains_key(&gid)
            && machine.revoked_grants.len() >= super::super::MAX_REVOKED_PRINCIPALS
        {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "revoked_grants reached maximum capacity of {}",
                super::super::MAX_REVOKED_PRINCIPALS
            )));
        }
        machine.revoked_grants.insert(gid, record.clone());
    } else {
        if !machine.revoked_principals.contains_key(&principal)
            && machine.revoked_principals.len() >= super::super::MAX_REVOKED_PRINCIPALS
        {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "revoked_principals reached maximum capacity of {}",
                super::super::MAX_REVOKED_PRINCIPALS
            )));
        }
        machine.revoked_principals.insert(principal.clone(), record.clone());
    }
    machine.catalog.bump_rv();
    machine.catalog.push_audit(crate::journal::SecretAuditEvent {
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
    debug_assert_eq!(record.revoked_at_index, log_index);
    debug_assert_eq!(record.revoked_at_term, term);
    Ok(super::super::CatalogApplyOutcome::PrincipalRevoked(record))
}

pub(super) fn record_break_glass(
    machine: &mut super::super::CatalogStateMachine,
    receipt: super::super::OfflineBreakGlassReceipt,
) -> core::result::Result<super::super::CatalogApplyOutcome, crate::identity::SecretError> {
    receipt.validate(&machine.custody_policy)?;
    if machine.break_glass_receipts.iter().any(|existing| existing.receipt_id == receipt.receipt_id) {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "duplicate offline break-glass receipt `{}`",
            receipt.receipt_id
        )));
    }
    if machine.break_glass_receipts.len() >= super::super::MAX_BREAK_GLASS_RECEIPTS {
        let _evicted = machine.break_glass_receipts.remove(0);
    }
    let receipt_id = receipt.receipt_id.clone();
    let actor = receipt.actor.clone();
    let recovered_ms = receipt.recovered_ms;
    machine.mandatory_kek_rotation_required = true;
    machine.break_glass_receipts.push(receipt);
    machine.catalog.bump_rv();
    machine.catalog.push_audit(crate::journal::SecretAuditEvent {
        seq: 0,
        timestamp_ms: recovered_ms,
        action: crate::journal::SecretAuditAction::OfflineBreakGlass,
        outcome: crate::journal::SecretAuditOutcome::Allowed,
        secret_id: None,
        version: Some(machine.kek_epoch),
        machine: None,
        unit: None,
        actor: Some(actor),
    });
    debug_assert!(machine.mandatory_kek_rotation_required);
    debug_assert!(machine.break_glass_receipts.len() <= super::super::MAX_BREAK_GLASS_RECEIPTS);
    Ok(super::super::CatalogApplyOutcome::BreakGlassRecorded {
        receipt_id,
        mandatory_kek_rotation_required: true,
    })
}
