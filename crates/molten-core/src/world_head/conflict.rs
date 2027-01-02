#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const WORLD_HEAD_CONFLICT_IDENTITY_DOMAIN: &str = "molten.world-head-conflict.identity.v1";

pub fn classify_tip_divergence(
    plans: &[super::TipTransitionPlan],
    maximum: u32,
) -> Result<Option<super::TipConflictSet>, Vec<super::TipError>> {
    if maximum == 0 {
        return Err(vec![super::TipError::InvalidBounds(super::TipBound::MaxConflicts)]);
    }
    let maximum =
        usize::try_from(maximum).map_err(|_| vec![super::TipError::InvalidBounds(super::TipBound::MaxConflicts)])?;
    if plans.len() < 2 {
        return Ok(None);
    }
    if plans.len() > maximum {
        return Err(vec![super::TipError::ConflictLimitExceeded]);
    }
    let Some(first_before) = plans[0].before.as_ref() else {
        return Err(vec![super::TipError::ConflictStateMismatch]);
    };
    if plans.iter().any(|plan| {
        plan.before.as_ref().is_none_or(|before| {
            before.branch_id != first_before.branch_id
                || before.head != first_before.head
                || before.generation != first_before.generation
                || before.policy_ref != first_before.policy_ref
        })
    }) {
        return Err(vec![super::TipError::ConflictStateMismatch]);
    }

    let mut unique = plans
        .iter()
        .map(|plan| super::TipConflictMember {
            claim_ref: plan.claim_ref.clone(),
            successor_head: plan.after.head.clone(),
        })
        .collect::<alloc::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    unique.sort();
    let successor_count = unique
        .iter()
        .map(|member| member.successor_head.clone())
        .collect::<alloc::collections::BTreeSet<_>>()
        .len();
    if successor_count < 2 {
        return Ok(None);
    }
    let conflict_ref = divergence_identity(first_before, &unique).map_err(|issue| vec![issue])?;
    debug_assert!(unique.len() >= 2);
    debug_assert!(unique.windows(2).all(|pair| pair[0] < pair[1]));
    Ok(Some(super::TipConflictSet {
        branch_id: first_before.branch_id.clone(),
        expected_head: first_before.head.clone(),
        expected_generation: first_before.generation,
        members: unique,
        conflict_ref,
    }))
}

fn divergence_identity(
    before: &super::TipState,
    members: &[super::TipConflictMember],
) -> Result<String, super::TipError> {
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_HEAD_CONFLICT_IDENTITY_DOMAIN);
    update_bytes(&mut hasher, before.branch_id.as_str().as_bytes())?;
    update_bytes(&mut hasher, before.head.as_str().as_bytes())?;
    hasher.update(&before.generation.to_le_bytes());
    update_bytes(&mut hasher, before.policy_ref.as_str().as_bytes())?;
    update_length(&mut hasher, members.len())?;
    for member in members {
        update_bytes(&mut hasher, member.claim_ref.as_str().as_bytes())?;
        update_bytes(&mut hasher, member.successor_head.as_str().as_bytes())?;
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn update_bytes(hasher: &mut blake3::Hasher, bytes: &[u8]) -> Result<(), super::TipError> {
    update_length(hasher, bytes.len())?;
    hasher.update(bytes);
    Ok(())
}

fn update_length(hasher: &mut blake3::Hasher, count: usize) -> Result<(), super::TipError> {
    let framed =
        u64::try_from(count).map_err(|_| super::TipError::InvalidBounds(super::TipBound::ConflictIdentityLength))?;
    hasher.update(&framed.to_le_bytes());
    Ok(())
}
