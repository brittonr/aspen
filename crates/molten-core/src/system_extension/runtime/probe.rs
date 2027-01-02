#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackObservation {
    pub callback: super::CallbackKind,
    pub invocation_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableConformanceInput {
    pub execution_profile: super::ExecutionProfile,
    pub required_callbacks: Vec<super::CallbackKind>,
    pub observations: Vec<CallbackObservation>,
    pub execution_binding_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutableConformanceIssue {
    EmptyRequiredCallbacks,
    TooManyItems { field: &'static str, actual: usize },
    DuplicateRequiredCallback(super::CallbackKind),
    DuplicateObservation(super::CallbackKind),
    MissingInvocation(super::CallbackKind),
    MissingExecutionBinding,
    MalformedExecutionBindingRef(String),
}

// r[impl molten.system_extension.final_validation]
pub fn validate_executable_conformance(input: &ExecutableConformanceInput) -> Vec<ExecutableConformanceIssue> {
    let mut issues = Vec::with_capacity(input.required_callbacks.len());
    if input.required_callbacks.is_empty() {
        issues.push(ExecutableConformanceIssue::EmptyRequiredCallbacks);
    }
    if input.required_callbacks.len() > super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push(ExecutableConformanceIssue::TooManyItems {
            field: "required-callbacks",
            actual: input.required_callbacks.len(),
        });
    }
    if input.observations.len() > super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push(ExecutableConformanceIssue::TooManyItems {
            field: "observations",
            actual: input.observations.len(),
        });
    }
    if input.execution_binding_refs.len() > super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push(ExecutableConformanceIssue::TooManyItems {
            field: "execution-binding-refs",
            actual: input.execution_binding_refs.len(),
        });
    }
    if super::duplicates(&input.required_callbacks) {
        for callback in &input.required_callbacks {
            if input.required_callbacks.iter().filter(|item| *item == callback).count() > 1 {
                issues.push(ExecutableConformanceIssue::DuplicateRequiredCallback(*callback));
                break;
            }
        }
    }
    let observed_callbacks: Vec<_> = input.observations.iter().map(|item| item.callback).collect();
    if super::duplicates(&observed_callbacks) {
        for callback in observed_callbacks {
            if input.observations.iter().filter(|item| item.callback == callback).count() > 1 {
                issues.push(ExecutableConformanceIssue::DuplicateObservation(callback));
                break;
            }
        }
    }
    for callback in &input.required_callbacks {
        let was_invoked = input
            .observations
            .iter()
            .find(|item| item.callback == *callback)
            .is_some_and(|item| item.invocation_count > 0);
        if !was_invoked {
            issues.push(ExecutableConformanceIssue::MissingInvocation(*callback));
        }
    }
    if input.execution_binding_refs.is_empty() {
        issues.push(ExecutableConformanceIssue::MissingExecutionBinding);
    }
    for reference in &input.execution_binding_refs {
        if !super::valid_ref(reference) {
            issues.push(ExecutableConformanceIssue::MalformedExecutionBindingRef(reference.clone()));
        }
    }
    debug_assert!(!input.required_callbacks.is_empty() || !issues.is_empty());
    debug_assert!(!input.execution_binding_refs.is_empty() || !issues.is_empty());
    issues
}
