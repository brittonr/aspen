//! Monotonic attenuation of effect handles: a child handle never widens its parent's scope,
//! operations, transfer policy, or lifetime.

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The child scope keeps the parent's run and session and any actor or turn the parent names.
pub fn validate_scope_narrows(parent: &EffectScope, child: &EffectScope) -> Result<()> {
    validate_scope(child)?;
    if parent.run_ref != child.run_ref || parent.session_ref != child.session_ref {
        return Err(KernelError::Denied("attenuated effect handle cannot widen run/session scope"));
    }
    if !keeps_bound(parent.actor_ref.as_deref(), child.actor_ref.as_deref()) {
        return Err(KernelError::Denied("attenuated effect handle cannot escape parent actor scope"));
    }
    if !keeps_bound(parent.turn_ref.as_deref(), child.turn_ref.as_deref()) {
        return Err(KernelError::Denied("attenuated effect handle cannot escape parent turn scope"));
    }
    Ok(())
}

/// An unbound parent admits any child; a bound parent admits only the same bound.
fn keeps_bound(parent: Option<&str>, child: Option<&str>) -> bool {
    parent.is_none_or(|parent| child == Some(parent))
}

/// The child operation set is valid and drawn from the parent's.
pub fn validate_operation_subset(parent: &[String], child: &[String]) -> Result<()> {
    validate_operations(child)?;
    match child.iter().find(|operation| !parent.contains(operation)) {
        Some(operation) => Err(KernelError::OperationOutsideParent {
            operation: operation.clone(),
        }),
        None => Ok(()),
    }
}

/// Parent and child transfer policies checked for monotonic attenuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferAttenuation<'a> {
    pub parent: &'a str,
    pub child: &'a str,
}

/// A local-only parent stays local-only, and attenuated delegation never becomes a remote proxy.
pub fn validate_transfer_attenuation(input: TransferAttenuation<'_>) -> Result<()> {
    let TransferAttenuation { parent, child } = input;
    validate_transfer(parent)?;
    validate_transfer(child)?;
    match parent {
        TRANSFER_LOCAL_ONLY if child != TRANSFER_LOCAL_ONLY => {
            Err(KernelError::Denied("attenuated effect handle cannot make a local-only parent transferable"))
        }
        TRANSFER_ATTENUATED_DELEGATION if child == TRANSFER_REMOTE_PROXY => {
            Err(KernelError::Denied("attenuated delegation handle cannot become a remote-proxy handle"))
        }
        _ => Ok(()),
    }
}

/// The child keeps the parent's expiry or an earlier one.
pub fn validate_expiry_attenuation(parent_expiry: Option<u64>, child_expiry: Option<u64>) -> Result<()> {
    match (parent_expiry, child_expiry) {
        (Some(parent), Some(child)) if child > parent => {
            Err(KernelError::Denied("attenuated effect handle expiry exceeds parent expiry"))
        }
        (Some(_), None) => Err(KernelError::Denied("attenuated effect handle cannot remove parent expiry")),
        _ => Ok(()),
    }
}

/// A handle's `not_before` bound never follows its expiry.
pub fn validate_handle_validity(not_before: Option<u64>, expires_at: Option<u64>) -> Result<()> {
    match (not_before, expires_at) {
        (Some(not_before), Some(expires_at)) if not_before > expires_at => {
            Err(KernelError::Denied("effect handle validity not-before exceeds expiry"))
        }
        _ => Ok(()),
    }
}
