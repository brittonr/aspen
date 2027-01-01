#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// Absence is an admitted inventory result, not generated data. A profile that
// declares a content-producing mode for the kind requires a present root.
// r[impl molten.audit_f13.output_kind]
// r[impl molten.audit_f13.absence]
pub(in crate::world_merge) fn reduce_absent(
    request: &super::super::WorldMergeRequest,
    root: &super::super::WorldMergeRootInput,
    outputs: &mut Vec<super::super::WorldMergedRoot>,
    issues: &mut Vec<super::super::WorldMergeIssue>,
) {
    if super::super::admission::is_runtime_sensitive(root.kind) {
        issues.push(super::super::WorldMergeIssue::RuntimeSensitiveRoot(root.kind));
        return;
    }
    if root.left.schema_ref != root.right.schema_ref {
        issues.push(super::super::WorldMergeIssue::IncompatibleSchema(root.kind));
        return;
    }
    match request.profile.root_modes.get(&root.kind) {
        Some(super::super::WorldMergeMode::IdenticalOnly | super::super::WorldMergeMode::AncestorReplacement) => {
            outputs.push(super::super::WorldMergedRoot {
                kind: root.kind,
                output: super::super::WorldMergeOutput::Absent,
            });
        }
        Some(_) => issues.push(super::super::WorldMergeIssue::UnsupportedAbsence(root.kind)),
        None => issues.push(super::super::WorldMergeIssue::ModeNotDeclared(root.kind)),
    }
}
