#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(in crate::world_merge) fn add_keyed(
    request: &super::super::WorldMergeRequest,
    root: &super::super::WorldMergeRootInput,
    outputs: &mut Vec<super::super::WorldMergedRoot>,
    conflicts: &mut Vec<super::super::WorldMergeConflict>,
    issues: &mut Vec<super::super::WorldMergeIssue>,
) {
    if root.kind != crate::world_commit::RootKind::DurableState {
        issues.push(super::super::WorldMergeIssue::RuntimeSensitiveRoot(root.kind));
        return;
    }
    match super::super::merge_keyed_values(
        root.kind,
        &root.base.keyed_values,
        &root.left.keyed_values,
        &root.right.keyed_values,
        &request.bounds,
    ) {
        Ok(mut result) => {
            if result.conflicts.is_empty() {
                let Some(schema) = present_schema(root) else {
                    issues.push(super::super::WorldMergeIssue::MissingOutputSchema(root.kind));
                    return;
                };
                outputs.push(super::super::WorldMergedRoot {
                    kind: root.kind,
                    output: super::super::WorldMergeOutput::Generated(super::super::WorldMergeGenerated {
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

fn present_schema(root: &super::super::WorldMergeRootInput) -> Option<super::super::WorldMergeSchemaRef> {
    [&root.base, &root.left, &root.right]
        .into_iter()
        .find(|value| value.root.is_some())
        .and_then(|value| value.schema_ref.clone())
}
