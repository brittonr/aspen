//! Fencing-token installation: the committed lock or election entry carrying an issued token.

use crate::error::CoordinationError;
use crate::error::Result;
use crate::state::CoordinationState;
use crate::state::CoordinationTokenClaim;
use crate::state::ElectionState;
use crate::state::LockState;
use crate::vocab::SERVICE_ELECTION;
use crate::vocab::SERVICE_LOCK;

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Inserts the lock or election entry for `claim` carrying exactly `token_ref`, the ref of the
/// fencing token bound to the claim's control-plane commit receipt. Only lock and election claims
/// issue tokens, and a claim never displaces a current holder.
pub fn install_token_claim(
    state: &mut CoordinationState,
    claim: &CoordinationTokenClaim,
    token_ref: &str,
) -> Result<()> {
    let is_displaced = match claim.service.as_str() {
        SERVICE_LOCK => state.locks.insert(claim.key.clone(), lock_entry(claim, token_ref)).is_some(),
        SERVICE_ELECTION => state.elections.insert(claim.key.clone(), election_entry(claim, token_ref)).is_some(),
        other => {
            return Err(CoordinationError::NoFencingToken {
                service: other.to_owned(),
            });
        }
    };
    if is_displaced {
        return Err(CoordinationError::DisplacedHolder {
            service: claim.service.clone(),
            key: claim.key.clone(),
        });
    }
    Ok(())
}

fn lock_entry(claim: &CoordinationTokenClaim, token_ref: &str) -> LockState {
    LockState {
        owner: claim.owner.clone(),
        token: claim.token,
        token_ref: token_ref.to_owned(),
        lease_epoch: claim.lease_epoch,
        lease_expires_at: claim.lease_expires_at,
    }
}

fn election_entry(claim: &CoordinationTokenClaim, token_ref: &str) -> ElectionState {
    ElectionState {
        leader: claim.owner.clone(),
        token: claim.token,
        token_ref: token_ref.to_owned(),
        lease_expires_at: claim.lease_expires_at,
    }
}
