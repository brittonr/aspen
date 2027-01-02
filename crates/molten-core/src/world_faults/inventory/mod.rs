#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod cases;
mod contracts;

use super::*;

// r[impl molten.world_faults.inventory]
pub fn standard_chaos_mutation_manifest() -> ChaosMutationInventory {
    ChaosMutationInventory {
        schema: WORLD_MUTATION_INVENTORY_SCHEMA,
        version: WORLD_MUTATION_INVENTORY_VERSION,
        rows: ChaosTamperKind::ALL.into_iter().map(contracts::expected_contract).collect(),
    }
}

pub fn registered_chaos_mutation_names() -> Vec<String> {
    ChaosTamperKind::ALL.into_iter().map(|mutation| mutation.as_str().to_string()).collect()
}

// r[impl molten.world_faults.inventory]
pub fn validate_chaos_mutation_manifest(
    inventory: &ChaosMutationInventory,
    product_mutations: &[String],
) -> Vec<ChaosError> {
    let mut issues = Vec::with_capacity(REQUIRED_WORLD_MUTATION_COUNT);
    if inventory.schema != WORLD_MUTATION_INVENTORY_SCHEMA {
        issues.push(ChaosError::SchemaMismatch("world-mutation-inventory"));
    }
    if inventory.version != WORLD_MUTATION_INVENTORY_VERSION {
        issues.push(ChaosError::InventoryVersionMismatch);
    }
    if inventory.rows.len() != REQUIRED_WORLD_MUTATION_COUNT {
        issues.push(ChaosError::InventoryRowCount {
            actual: inventory.rows.len(),
            expected: REQUIRED_WORLD_MUTATION_COUNT,
        });
    }

    let mut observed = alloc::collections::BTreeSet::new();
    for row in &inventory.rows {
        if !observed.insert(row.mutation) {
            issues.push(ChaosError::DuplicateMutation(row.mutation));
            continue;
        }
        if row != &contracts::expected_contract(row.mutation) {
            issues.push(ChaosError::InventoryContractMismatch(row.mutation));
        }
        validate_required_contract(row, &mut issues);
    }
    for mutation in ChaosTamperKind::ALL {
        if !observed.contains(&mutation) {
            issues.push(ChaosError::MissingMutation(mutation));
        }
    }

    let expected_names = registered_chaos_mutation_names().into_iter().collect::<alloc::collections::BTreeSet<_>>();
    let product_names = product_mutations.iter().cloned().collect::<alloc::collections::BTreeSet<_>>();
    for mutation in product_names.difference(&expected_names) {
        issues.push(ChaosError::UnknownProductMutation(mutation.clone()));
    }
    for mutation in expected_names.difference(&product_names) {
        issues.push(ChaosError::ProductMutationMissing(mutation.clone()));
    }
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!issues.is_empty() || observed.len() == REQUIRED_WORLD_MUTATION_COUNT);
    issues
}

fn validate_required_contract(row: &ChaosMutationCovenant, issues: &mut Vec<ChaosError>) {
    let initial_len = issues.len();
    for phase in FaultPhase::ALL {
        if !row.required_phases.contains(&phase) {
            issues.push(ChaosError::MissingRequiredPhase {
                mutation: row.mutation,
                phase,
            });
        }
    }
    for required in cases::expected_failure_scenarios(row.mutation) {
        if !row.required_cases.contains(&required) {
            issues.push(ChaosError::MissingRequiredFailureCase {
                mutation: row.mutation,
                case: required,
            });
        }
    }
    let is_witness_support_exact = if row.mutation == ChaosTamperKind::Witness {
        row.support == TamperSupport::UnsupportedIndependentWitness
    } else {
        row.support == TamperSupport::Supported
    };
    if !is_witness_support_exact {
        issues.push(ChaosError::WitnessSupportOverclaim);
    }
    debug_assert!(issues.len() >= initial_len);
    debug_assert!(issues.len() > initial_len || is_witness_support_exact);
}
