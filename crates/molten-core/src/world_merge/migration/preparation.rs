#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// Validate all results against the original request before replacing any value.
// r[impl molten.audit_f06.binding]
pub(in crate::world_merge) fn prepare_values(
    request: &mut super::super::JoinRequest,
    mut materializations: Vec<super::MaterializedJoinEvolution>,
) -> Result<(String, Vec<super::JoinEvolutionEvidence>), Vec<super::super::JoinIssue>> {
    let expected = super::admit_join_migrations(request)?;
    if materializations.len() != expected.len() {
        return Err(vec![
            expected.first().map_or(super::super::JoinIssue::MigrationResultUnexpected, |conversion| {
                super::super::JoinIssue::MigrationResultMissing(conversion.kind)
            }),
        ]);
    }
    materializations.sort_by_key(|result| (result.evidence.conversion.kind, result.evidence.conversion.side));
    for (conversion, result) in expected.iter().zip(&materializations) {
        if conversion != &result.evidence.conversion {
            return Err(vec![super::super::JoinIssue::MigrationResultMismatch(conversion.kind)]);
        }
    }
    let original_ref = super::identity::request_ref(request).map_err(|issue| vec![issue])?;
    let mut evidence = Vec::with_capacity(materializations.len());
    for result in materializations {
        let conversion = &result.evidence.conversion;
        let root = request
            .roots
            .iter_mut()
            .find(|root| root.kind == conversion.kind)
            .ok_or_else(|| vec![super::super::JoinIssue::MigrationResultMismatch(conversion.kind)])?;
        let value = conversion.side.value_mut(root);
        value.root = Some(
            crate::world_commit::RevisionRootRef::parse(conversion.kind, result.evidence.result_ref.clone())
                .map_err(|_| vec![super::super::JoinIssue::MigrationResultMismatch(conversion.kind)])?,
        );
        value.schema_ref = Some(conversion.binding.target_schema.clone());
        value.canonical_bytes = Some(result.canonical_bytes);
        value.keyed_values = result.keyed_values;
        evidence.push(result.evidence);
    }
    debug_assert_eq!(evidence.len(), expected.len());
    debug_assert!(!original_ref.is_empty());
    Ok((original_ref, evidence))
}

// A selected converted value has new content, so publish it as generated data.
// The original source root is retained only in immutable conversion evidence.
// r[impl molten.audit_f06.publication]
pub(in crate::world_merge) fn restore_generated_outputs(
    request: &mut super::super::JoinRequest,
    migrations: &[super::JoinEvolutionEvidence],
    outputs: &mut [super::super::JoinMergedRoot],
) -> Result<(), super::super::JoinIssue> {
    let initial_len = outputs.len();
    let mut restored_count = 0_usize;
    for output in outputs.iter_mut() {
        let super::super::JoinOutput::Selected(selected) = output.output.clone() else {
            continue;
        };
        let Some(evidence) = migrations
            .iter()
            .find(|evidence| evidence.conversion.kind == output.kind && evidence.result_ref == selected.as_str())
        else {
            continue;
        };
        let Some(root) = request.roots.iter_mut().find(|root| root.kind == output.kind) else {
            continue;
        };
        let value = evidence.conversion.side.value_mut(root);
        let Some(schema) = value.schema_ref.clone() else {
            return Err(super::super::JoinIssue::MissingOutputSchema(output.kind));
        };
        output.output = super::super::JoinOutput::Generated(super::super::JoinGenerated {
            schema,
            values: core::mem::take(&mut value.keyed_values),
            bytes: value.canonical_bytes.take(),
        });
        restored_count = restored_count.saturating_add(1);
    }
    debug_assert_eq!(outputs.len(), initial_len);
    debug_assert!(restored_count <= outputs.len());
    Ok(())
}
