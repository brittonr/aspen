//! Fencing tokens: the token record bound to a control-plane commit receipt, and installation of
//! the committed lock or election entry carrying it.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencingToken {
    pub token_ref: String,
    pub key: String,
    pub owner: String,
    pub token: u64,
    pub lease_epoch: u64,
    pub commit_receipt_ref: String,
    pub value: molten_preserves_core::model::PackedValue,
}

pub fn fencing_token_value(
    key: &str,
    owner: &str,
    token: u64,
    lease_epoch: u64,
    commit_receipt_ref: &str,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::checks::validate_key(key)?;
    crate::checks::validate_session(owner)?;
    crate::refcheck::validate_ref(commit_receipt_ref, "coordination token commit receipt ref")?;
    Ok(molten_preserves_core::build::record("fencing-token-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_FENCING_TOKEN_SCHEMA),
        molten_preserves_core::build::record("key", vec![molten_preserves_core::build::string(key)]),
        molten_preserves_core::build::record("owner", vec![molten_preserves_core::build::string(owner)]),
        molten_preserves_core::build::record("token", vec![molten_preserves_core::build::u64_value(token)]),
        molten_preserves_core::build::record("lease-epoch", vec![molten_preserves_core::build::u64_value(lease_epoch)]),
        molten_preserves_core::build::record("commit", vec![molten_preserves_core::build::string(commit_receipt_ref)]),
        crate::values::checks_value(&[("fencing-token-monotonic", "pass"), ("commit-bound", "pass")]),
    ]))
}

pub fn parse_fencing_token(value: &molten_preserves_core::model::PackedValue) -> crate::denial::Result<FencingToken> {
    let fields = crate::values::simple_record(value, "fencing-token-v1", 7)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_FENCING_TOKEN_SCHEMA,
        "coordination fencing token schema",
    )?;
    let key = crate::values::record_string(&fields[1], "key")?;
    let owner = crate::values::record_string(&fields[2], "owner")?;
    let token = crate::values::record_u64(&fields[3], "token")?;
    let lease_epoch = crate::values::record_u64(&fields[4], "lease-epoch")?;
    let commit_receipt_ref = crate::values::record_ref(&fields[5], "commit")?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[6])?,
        "fencing-token-monotonic",
        "coordination fencing token",
    )?;
    Ok(FencingToken {
        token_ref: crate::values::canonical_hash(value),
        key,
        owner,
        token,
        lease_epoch,
        commit_receipt_ref,
        value: value.clone(),
    })
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Issues the claimed fencing token bound to `commit_receipt_ref` and inserts the lock or election
/// entry carrying exactly that token's `token_ref`.
pub fn bind_token_claim(
    state: &mut crate::committed::CoordinationState,
    claim: &crate::committed::CoordinationTokenClaim,
    commit_receipt_ref: &str,
) -> crate::denial::Result<FencingToken> {
    let value = fencing_token_value(&claim.key, &claim.owner, claim.token, claim.lease_epoch, commit_receipt_ref)?;
    let token = parse_fencing_token(&value)?;
    install_token_claim(state, claim, &token.token_ref)?;
    Ok(token)
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Inserts the lock or election entry for `claim` carrying exactly `token_ref`, the ref of the
/// fencing token bound to the claim's control-plane commit receipt. Only lock and election claims
/// issue tokens, and a claim never displaces a current holder.
pub fn install_token_claim(
    state: &mut crate::committed::CoordinationState,
    claim: &crate::committed::CoordinationTokenClaim,
    token_ref: &str,
) -> crate::denial::Result<()> {
    let is_displaced = match claim.service.as_str() {
        crate::vocab::SERVICE_LOCK => state.locks.insert(claim.key.clone(), lock_entry(claim, token_ref)).is_some(),
        crate::vocab::SERVICE_ELECTION => {
            state.elections.insert(claim.key.clone(), election_entry(claim, token_ref)).is_some()
        }
        other => {
            return Err(crate::denial::CoordinationError::NoFencingToken {
                service: other.to_owned(),
            });
        }
    };
    if is_displaced {
        return Err(crate::denial::CoordinationError::DisplacedHolder {
            service: claim.service.clone(),
            key: claim.key.clone(),
        });
    }
    Ok(())
}

fn lock_entry(claim: &crate::committed::CoordinationTokenClaim, token_ref: &str) -> crate::committed::LockState {
    crate::committed::LockState {
        owner: claim.owner.clone(),
        token: claim.token,
        token_ref: token_ref.to_owned(),
        lease_epoch: claim.lease_epoch,
        lease_expires_at: claim.lease_expires_at,
    }
}

fn election_entry(
    claim: &crate::committed::CoordinationTokenClaim,
    token_ref: &str,
) -> crate::committed::ElectionState {
    crate::committed::ElectionState {
        leader: claim.owner.clone(),
        token: claim.token,
        token_ref: token_ref.to_owned(),
        lease_expires_at: claim.lease_expires_at,
    }
}
