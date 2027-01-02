use super::super::WorldMergeHandler;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Admits the declared handler profile for a root before any handler input is formed.
///
/// The profile must be pure, bound to the merge policy, and declare the exact schema of every
/// present base, left, and right root; a handler never interprets bytes of another schema.
// r[impl molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
pub(in crate::world_merge) fn admitted_handler_profile<'a>(
    request: &'a super::super::JoinRequest,
    root: &super::super::JoinRootInput,
) -> Result<&'a super::super::JoinApplicationHandlerProfile, super::super::JoinIssue> {
    let Some(profile) = request.profile.handlers.get(&root.kind) else {
        return Err(super::super::JoinIssue::HandlerMissing(root.kind));
    };
    if !profile.pure || profile.policy_ref != request.profile.policy_ref {
        return Err(super::super::JoinIssue::HandlerEffectRequested(root.kind));
    }
    let is_input_schema_admitted = [&root.base, &root.left, &root.right]
        .into_iter()
        .filter(|value| value.root.is_some())
        .all(|value| value.schema_ref.as_ref() == Some(&profile.input_schema));
    if !is_input_schema_admitted {
        return Err(super::super::JoinIssue::HandlerInputSchemaMismatch(root.kind));
    }
    Ok(profile)
}

pub(in crate::world_merge) fn add_apply_handler(
    request: &super::super::JoinRequest,
    root: &super::super::JoinRootInput,
    handler: Option<&dyn WorldMergeHandler>,
    outputs: &mut Vec<super::super::JoinMergedRoot>,
    issues: &mut Vec<super::super::JoinIssue>,
) {
    let profile = match admitted_handler_profile(request, root) {
        Ok(profile) => profile,
        Err(issue) => {
            issues.push(issue);
            return;
        }
    };
    let Some(handler) = handler else {
        issues.push(super::super::JoinIssue::HandlerMissing(root.kind));
        return;
    };
    if handler.profile() != profile {
        issues.push(super::super::JoinIssue::HandlerMismatch(root.kind));
        return;
    }
    let (Some(base), Some(left), Some(right)) = (
        root.base.canonical_bytes.as_deref(),
        root.left.canonical_bytes.as_deref(),
        root.right.canonical_bytes.as_deref(),
    ) else {
        issues.push(super::super::JoinIssue::UnavailableRoot(root.kind));
        return;
    };
    let input = super::super::JoinApplicationJoinInput {
        kind: root.kind,
        base,
        left,
        right,
    };
    let Ok(output) = handler.merge(&input) else {
        issues.push(super::super::JoinIssue::HandlerFailed(root.kind));
        return;
    };
    if output.requested_effect {
        issues.push(super::super::JoinIssue::HandlerEffectRequested(root.kind));
        return;
    }
    let Ok(output_bytes) = u64::try_from(output.canonical_bytes.len()) else {
        issues.push(super::super::JoinIssue::ValueLimitExceeded);
        return;
    };
    if output_bytes > profile.max_output_bytes || output_bytes > request.bounds.max_value_bytes {
        issues.push(super::super::JoinIssue::ValueLimitExceeded);
        return;
    }
    debug_assert!(!output.requested_effect);
    debug_assert!(output_bytes <= profile.max_output_bytes && output_bytes <= request.bounds.max_value_bytes);
    outputs.push(super::super::JoinMergedRoot {
        kind: root.kind,
        output: super::super::JoinOutput::Generated(super::super::JoinGenerated {
            schema: profile.output_schema.clone(),
            values: alloc::collections::BTreeMap::new(),
            bytes: Some(output.canonical_bytes),
        }),
    });
}
