//! Underfull last-group rebalancing for internal Prolly levels.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[cfg(test)]
mod tests;

// r[impl molten.prolly.rebalance_enforces_max_node_bytes]
/// Top up an underfull last internal group from its left sibling, or merge
/// the two, without ever producing a group beyond `max_fanout` or
/// `max_node_bytes`.
///
/// A group split for bytes may be unable to take a borrowed child or merge
/// with its sibling. The last group then stays below `min_fanout`: every group
/// still satisfies both upper bounds, and readers do not require a minimum
/// fanout, so the build never produces a node it cannot encode.
/// Domain result of rebalancing internal child groups.
pub(super) struct BalancedGroups {
    pub(super) groups: Vec<Vec<ChildRange>>,
}

pub(super) fn compact_last_group(
    profile: &MerkleSpec,
    mut groups: Vec<Vec<ChildRange>>,
) -> Result<BalancedGroups, MerkleError> {
    if groups.len() < 2 {
        return Ok(BalancedGroups { groups });
    }
    let minimum = usize::from(profile.min_fanout);
    let maximum = usize::from(profile.max_fanout);
    let last_index = groups.len().saturating_sub(1);
    let mut candidate = Vec::with_capacity(minimum);
    while groups[last_index].len() < minimum && groups[last_index.saturating_sub(1)].len() > minimum {
        let moved = groups[last_index.saturating_sub(1)].last().ok_or(MerkleError::InternalFanoutExceeded)?;
        candidate.clear();
        candidate.push(moved.clone());
        candidate.extend(groups[last_index].iter().cloned());
        if internal_encoded_len(profile, &candidate)? > profile.max_node_bytes {
            break;
        }
        groups[last_index.saturating_sub(1)].pop();
        groups[last_index].clear();
        groups[last_index].extend(candidate.drain(..));
    }
    if groups[last_index].len() < minimum {
        let combined = groups[last_index.saturating_sub(1)]
            .len()
            .checked_add(groups[last_index].len())
            .ok_or(MerkleError::InternalFanoutExceeded)?;
        if combined > maximum {
            return Ok(BalancedGroups { groups });
        }
        let mut merged = Vec::with_capacity(combined);
        merged.extend(groups[last_index.saturating_sub(1)].iter().cloned());
        merged.extend(groups[last_index].iter().cloned());
        if internal_encoded_len(profile, &merged)? > profile.max_node_bytes {
            return Ok(BalancedGroups { groups });
        }
        groups.pop();
        groups[last_index.saturating_sub(1)] = merged;
    }
    debug_assert!(!groups.is_empty());
    debug_assert!(groups.iter().all(|group| group.len() <= maximum));
    Ok(BalancedGroups { groups })
}
