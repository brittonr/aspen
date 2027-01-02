#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_payload(
    conversion: &super::AdmittedJoinEvolution,
    bytes: &[u8],
    keyed: &alloc::collections::BTreeMap<String, Vec<u8>>,
) -> Result<(), super::super::JoinIssue> {
    if bytes.is_empty() {
        return Err(super::super::JoinIssue::MigrationResultMalformed(conversion.kind));
    }
    if keyed.len() as u64 > u64::from(conversion.max_keys) {
        return Err(super::super::JoinIssue::KeyLimitExceeded);
    }
    let mut actual = bytes.len() as u64;
    for (key, value) in keyed {
        actual = actual
            .checked_add(key.len() as u64)
            .and_then(|total| total.checked_add(value.len() as u64))
            .ok_or(super::super::JoinIssue::ValueLimitExceeded)?;
    }
    if actual > conversion.max_output_bytes {
        return Err(super::super::JoinIssue::MigrationResultOversized {
            kind: conversion.kind,
            actual,
            maximum: conversion.max_output_bytes,
        });
    }
    debug_assert!(!bytes.is_empty());
    debug_assert!(actual <= conversion.max_output_bytes);
    Ok(())
}

// r[impl molten.audit_f06.binding]
// r[impl molten.audit_f06.publication]
pub fn validate_join_evolution_outcome(
    conversion: &super::AdmittedJoinEvolution,
    result: super::JoinEvolutionResult,
) -> Result<super::MaterializedJoinEvolution, super::super::JoinIssue> {
    if result.conversion_ref != conversion.conversion_ref || result.target_schema != conversion.binding.target_schema {
        return Err(super::super::JoinIssue::MigrationResultMismatch(conversion.kind));
    }
    validate_payload(conversion, &result.canonical_bytes, &result.keyed_values)?;
    if super::identity::payload_ref(&result.canonical_bytes, &result.keyed_values)? != result.result_ref {
        return Err(super::super::JoinIssue::MigrationResultMismatch(conversion.kind));
    }
    Ok(super::MaterializedJoinEvolution {
        evidence: super::JoinEvolutionEvidence {
            conversion: conversion.clone(),
            result_ref: result.result_ref,
        },
        canonical_bytes: result.canonical_bytes,
        keyed_values: result.keyed_values,
    })
}
