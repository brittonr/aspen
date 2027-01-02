use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn sequence_operations(request: &OpsWorkflowCall) -> Result<Vec<OpsOperationCall>, Vec<OpsWorkflowIssue>> {
    if request.operations.len() > MAX_WORLD_OPERATOR_OPERATIONS {
        return Err(vec![OpsWorkflowIssue::OperationLimitExceeded]);
    }
    let operations = request
        .operations
        .iter()
        .map(|operation| (operation.operation_id.clone(), operation.clone()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let mut incoming = request
        .operations
        .iter()
        .map(|operation| (operation.operation_id.clone(), operation.dependencies.len()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let mut outgoing = alloc::collections::BTreeMap::<String, Vec<String>>::new();
    for operation in &request.operations {
        for dependency in &operation.dependencies {
            outgoing.entry(dependency.clone()).or_default().push(operation.operation_id.clone());
        }
    }
    for targets in outgoing.values_mut() {
        targets.sort();
    }
    let mut ready = initial_ready(&request.operations, &incoming);
    let mut ordered = Vec::with_capacity(request.operations.len());
    while let Some((_, operation_id)) = ready.pop_first() {
        let Some(operation) = operations.get(&operation_id).cloned() else {
            return Err(vec![OpsWorkflowIssue::MissingDependency(operation_id)]);
        };
        ordered.push(operation);
        release_dependents(&operation_id, &operations, &outgoing, &mut incoming, &mut ready)?;
    }
    if ordered.len() == request.operations.len() {
        debug_assert_eq!(ordered.len(), request.operations.len());
        debug_assert!(ready.is_empty());
        Ok(ordered)
    } else {
        Err(vec![OpsWorkflowIssue::DependencyCycle])
    }
}

fn initial_ready(
    operations: &[OpsOperationCall],
    incoming: &alloc::collections::BTreeMap<String, usize>,
) -> alloc::collections::BTreeSet<(OpsOperationKind, String)> {
    operations
        .iter()
        .filter(|operation| incoming.get(&operation.operation_id) == Some(&0))
        .map(|operation| (operation.kind, operation.operation_id.clone()))
        .collect()
}

fn release_dependents(
    operation_id: &str,
    operations: &alloc::collections::BTreeMap<String, OpsOperationCall>,
    outgoing: &alloc::collections::BTreeMap<String, Vec<String>>,
    incoming: &mut alloc::collections::BTreeMap<String, usize>,
    ready: &mut alloc::collections::BTreeSet<(OpsOperationKind, String)>,
) -> Result<(), Vec<OpsWorkflowIssue>> {
    let Some(targets) = outgoing.get(operation_id) else {
        return Ok(());
    };
    for target in targets {
        let Some(count) = incoming.get_mut(target) else {
            return Err(vec![OpsWorkflowIssue::MissingDependency(target.clone())]);
        };
        let Some(next_count) = count.checked_sub(1) else {
            return Err(vec![OpsWorkflowIssue::DependencyCycle]);
        };
        *count = next_count;
        if next_count == 0 {
            let Some(operation) = operations.get(target) else {
                return Err(vec![OpsWorkflowIssue::MissingDependency(target.clone())]);
            };
            ready.insert((operation.kind, target.clone()));
        }
    }
    debug_assert!(outgoing.contains_key(operation_id));
    debug_assert!(ready.len() <= operations.len());
    Ok(())
}
