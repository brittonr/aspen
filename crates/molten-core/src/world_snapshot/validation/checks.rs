use super::super::model::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_snapshot.logical]
pub(super) fn validate_components(descriptor: &CheckpointDescriptor, issues: &mut Vec<CheckpointIssue>) {
    if descriptor.components.len() > MAX_SNAPSHOT_COMPONENTS {
        issues.push(CheckpointIssue::TooManyComponents);
    }
    let required = match descriptor.class {
        CheckpointClass::Logical => LOGICAL_COMPONENTS,
        CheckpointClass::Opaque => OPAQUE_COMPONENTS,
    };
    let mut observed = alloc::collections::BTreeSet::new();
    for component in &descriptor.components {
        if !observed.insert(component.kind) {
            issues.push(CheckpointIssue::DuplicateComponent(component.kind));
        }
        if !required.contains(&component.kind) {
            issues.push(CheckpointIssue::UnexpectedComponent(component.kind));
        }
        if component.identity.is_empty() {
            issues.push(CheckpointIssue::EmptyIdentity);
        } else if !crate::shared::is_canonical_blake3_ref(&component.identity) {
            issues.push(CheckpointIssue::InvalidContentIdentity);
        }
        let expected_owner = match (descriptor.class, component.kind) {
            (CheckpointClass::Opaque, CheckpointComponentKind::MachineDescriptor)
            | (CheckpointClass::Opaque, CheckpointComponentKind::CpuState)
            | (CheckpointClass::Opaque, CheckpointComponentKind::Memory)
            | (CheckpointClass::Opaque, CheckpointComponentKind::DeviceState)
            | (CheckpointClass::Opaque, CheckpointComponentKind::DiskState)
            | (CheckpointClass::Opaque, CheckpointComponentKind::BackendState) => ComponentOwner::ChaosControl,
            _ => ComponentOwner::Molten,
        };
        if component.owner != expected_owner {
            issues.push(CheckpointIssue::WrongOwner(component.kind));
        }
        match (component.kind.root_kind(), &component.root) {
            (Some(expected), Some(root)) if root.kind() != expected => {
                issues.push(CheckpointIssue::WrongRootKind(component.kind));
            }
            (Some(_), None) => issues.push(CheckpointIssue::MissingRoot(component.kind)),
            (None, Some(_)) => issues.push(CheckpointIssue::UnexpectedRoot(component.kind)),
            _ => {}
        }
    }
    for kind in required {
        if !observed.contains(kind) {
            issues.push(CheckpointIssue::MissingComponent(*kind));
        }
    }
    debug_assert!(observed.len() <= descriptor.components.len());
    debug_assert!(!required.is_empty());
}

// r[impl molten.world_snapshot.cohort]
pub(super) fn validate_cohort(
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
    issues: &mut Vec<CheckpointIssue>,
) {
    if descriptor.cohort.cohort_ref != destination.cohort_ref {
        issues.push(CheckpointIssue::CohortIdentityMismatch);
    }
    if descriptor.cohort.facts.len() > MAX_COHORT_FACTS || destination.facts.len() > MAX_COHORT_FACTS {
        issues.push(CheckpointIssue::TooManyCohortFacts);
    }
    let required = match descriptor.class {
        CheckpointClass::Logical => LOGICAL_COHORT_FACTS,
        CheckpointClass::Opaque => OPAQUE_COHORT_FACTS,
    };
    let source = cohort_map(&descriptor.cohort.facts, required, issues);
    let target = cohort_map(&destination.facts, required, issues);
    for kind in required {
        match (source.get(kind), target.get(kind)) {
            (Some(left), Some(right)) if left != right => {
                issues.push(CheckpointIssue::CohortMismatch(*kind));
            }
            (Some(_), Some(_)) => {}
            _ => issues.push(CheckpointIssue::MissingCohortFact(*kind)),
        }
    }
    debug_assert!(source.len() <= descriptor.cohort.facts.len());
    debug_assert!(target.len() <= destination.facts.len());
}

fn cohort_map<'a>(
    facts: &'a [CohortFact],
    required: &[CohortFactKind],
    issues: &mut Vec<CheckpointIssue>,
) -> alloc::collections::BTreeMap<CohortFactKind, &'a str> {
    let mut values = alloc::collections::BTreeMap::new();
    for fact in facts {
        if fact.identity.is_empty() {
            issues.push(CheckpointIssue::EmptyIdentity);
        } else if !crate::shared::is_canonical_blake3_ref(&fact.identity) {
            issues.push(CheckpointIssue::InvalidContentIdentity);
        }
        if !required.contains(&fact.kind) {
            issues.push(CheckpointIssue::UnexpectedCohortFact(fact.kind));
        }
        if values.insert(fact.kind, fact.identity.as_str()).is_some() {
            issues.push(CheckpointIssue::DuplicateCohortFact(fact.kind));
        }
    }
    values
}
