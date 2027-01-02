#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(in crate::world_merge) fn add_indexed(
    request: &super::super::JoinRequest,
    root: &super::super::JoinRootInput,
    outputs: &mut Vec<super::super::JoinMergedRoot>,
    conflicts: &mut Vec<super::super::JoinConflict>,
    issues: &mut Vec<super::super::JoinIssue>,
) {
    if root.kind != crate::world_commit::RootKind::DurableState {
        issues.push(super::super::JoinIssue::RuntimeSensitiveRoot(root.kind));
        return;
    }
    debug_assert_eq!(root.kind, crate::world_commit::RootKind::DurableState);
    match super::super::join_keyed_values(
        root.kind,
        &root.base.keyed_values,
        &root.left.keyed_values,
        &root.right.keyed_values,
        &request.bounds,
    ) {
        Ok(mut result) => {
            if result.conflicts.is_empty() {
                let Some(schema) = present_schema(root) else {
                    issues.push(super::super::JoinIssue::MissingOutputSchema(root.kind));
                    return;
                };
                debug_assert!(result.conflicts.is_empty());
                outputs.push(super::super::JoinMergedRoot {
                    kind: root.kind,
                    output: super::super::JoinOutput::Generated(super::super::JoinGenerated {
                        schema,
                        values: result.values,
                        bytes: None,
                    }),
                });
            }
            conflicts.append(&mut result.conflicts);
        }
        Err(issue) => issues.push(issue),
    }
}

fn present_schema(root: &super::super::JoinRootInput) -> Option<super::super::WorldMergeSchemaRef> {
    [&root.base, &root.left, &root.right]
        .into_iter()
        .find(|value| value.root.is_some())
        .and_then(|value| value.schema_ref.clone())
}
