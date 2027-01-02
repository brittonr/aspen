#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn delta_join_roots(request: &super::JoinRequest) -> Result<super::JoinDiffReport, Vec<super::JoinIssue>> {
    let maximum =
        usize::try_from(request.bounds.max_roots).map_err(|_| vec![super::JoinIssue::InvalidBounds("max_roots")])?;
    if request.roots.len() > maximum {
        return Err(vec![super::JoinIssue::RootLimitExceeded]);
    }
    let unique = request.roots.iter().map(|input| input.kind).collect::<alloc::collections::BTreeSet<_>>();
    if unique.len() != request.roots.len() {
        return Err(vec![super::JoinIssue::DuplicateRoot]);
    }
    let mut roots = request
        .roots
        .iter()
        .map(|input| super::JoinRootDiff {
            kind: input.kind,
            class: classify_root(input, request.profile.root_modes.contains_key(&input.kind)),
        })
        .collect::<Vec<_>>();
    roots.sort_by_key(|root| root.kind);
    let mut source_heads = request.source_heads.clone();
    source_heads.sort();
    debug_assert_eq!(roots.len(), request.roots.len());
    debug_assert!(roots.windows(2).all(|pair| pair[0].kind < pair[1].kind));
    Ok(super::JoinDiffReport {
        base_head: request.base_head.clone(),
        source_heads,
        roots,
    })
}

fn classify_root(input: &super::JoinRootInput, is_profile_included: bool) -> super::JoinRootDiffClass {
    if !is_profile_included {
        return super::JoinRootDiffClass::ProfileExcluded;
    }
    if !input.base.available || !input.left.available || !input.right.available {
        return super::JoinRootDiffClass::Unavailable;
    }
    let present = [&input.base, &input.left, &input.right].into_iter().filter(|value| value.root.is_some());
    if present.clone().next().is_none() {
        return super::JoinRootDiffClass::Absent;
    }
    // Creation and deletion are changes: a root absent from base, left, or right is compared
    // with the present sides rather than reported as wholly absent, and a side missing its root
    // is never reported as equal to the other side.
    // r[impl molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    if !schemas_compatible(present) {
        return super::JoinRootDiffClass::Incompatible;
    }
    debug_assert!(is_profile_included);
    debug_assert!(input.base.available && input.left.available && input.right.available);
    if input.left.root.is_some() && input.left.root == input.right.root {
        super::JoinRootDiffClass::Equal
    } else {
        super::JoinRootDiffClass::Changed
    }
}

fn schemas_compatible<'a>(mut present: impl Iterator<Item = &'a super::JoinValue>) -> bool {
    let Some(first) = present.next() else {
        return true;
    };
    present.all(|value| value.schema_ref == first.schema_ref)
}
