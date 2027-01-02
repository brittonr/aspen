#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// Absence is an admitted inventory result, not generated data. A profile that
// declares a content-producing mode for the kind requires a present root.
// r[impl molten.audit_f13.output_kind]
// r[impl molten.audit_f13.absence]
pub(in crate::world_merge) fn reduce_absent(
    request: &super::super::JoinRequest,
    root: &super::super::JoinRootInput,
    outputs: &mut Vec<super::super::JoinMergedRoot>,
    issues: &mut Vec<super::super::JoinIssue>,
) {
    let initial_outputs = outputs.len();
    let initial_issues = issues.len();
    if super::super::admission::is_runtime_sensitive(root.kind) {
        issues.push(super::super::JoinIssue::RuntimeSensitiveRoot(root.kind));
        return;
    }
    if root.left.schema_ref != root.right.schema_ref {
        issues.push(super::super::JoinIssue::IncompatibleSchema(root.kind));
        return;
    }
    match request.profile.root_modes.get(&root.kind) {
        Some(super::super::JoinMode::IdenticalOnly | super::super::JoinMode::AncestorReplacement) => {
            outputs.push(super::super::JoinMergedRoot {
                kind: root.kind,
                output: super::super::JoinOutput::Absent,
            });
        }
        Some(_) => issues.push(super::super::JoinIssue::UnsupportedAbsence(root.kind)),
        None => issues.push(super::super::JoinIssue::ModeNotDeclared(root.kind)),
    }
    debug_assert!(!super::super::admission::is_runtime_sensitive(root.kind));
    debug_assert_eq!(
        outputs
            .len()
            .saturating_sub(initial_outputs)
            .saturating_add(issues.len().saturating_sub(initial_issues)),
        1
    );
}
