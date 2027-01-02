#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackOutcome {
    pub output_refs: Vec<String>,
    pub effects: Vec<super::TypedEffectRequest>,
    pub state_ref: Option<String>,
    pub checkpoint_ref: Option<String>,
    pub health: super::HealthState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackOutcomeIssue {
    TooManyItems {
        field: &'static str,
        actual: usize,
    },
    DuplicateRef {
        field: &'static str,
        value: String,
    },
    MalformedRef {
        field: &'static str,
        value: String,
    },
    MissingCheckpointRef,
    MissingStateRef,
    StaleGeneration {
        actual: super::Generation,
        active: super::Generation,
    },
    StaleIncarnation {
        actual: super::Incarnation,
        active: super::Incarnation,
    },
    Effect(super::EffectIssue),
}

// r[impl molten.system_extension.incarnation_fencing]
// r[impl molten.system_extension.typed_effects]
pub fn validate_callback_outcome(
    manifest: &super::AdmittedSystemExtensionManifest,
    active_generation: super::Generation,
    active_incarnation: super::Incarnation,
    invocation: &super::CallbackInvocation,
    outcome: &CallbackOutcome,
) -> Vec<CallbackOutcomeIssue> {
    let mut issues = Vec::with_capacity(outcome.effects.len());
    if invocation.generation != active_generation {
        issues.push(CallbackOutcomeIssue::StaleGeneration {
            actual: invocation.generation,
            active: active_generation,
        });
    }
    if invocation.incarnation != active_incarnation {
        issues.push(CallbackOutcomeIssue::StaleIncarnation {
            actual: invocation.incarnation,
            active: active_incarnation,
        });
    }
    validate_outcome_refs("output-refs", &outcome.output_refs, &mut issues);
    for (field, reference) in [
        ("state-ref", outcome.state_ref.as_ref()),
        ("checkpoint-ref", outcome.checkpoint_ref.as_ref()),
    ] {
        if let Some(reference) = reference
            && !super::valid_ref(reference)
        {
            issues.push(CallbackOutcomeIssue::MalformedRef {
                field,
                value: reference.clone(),
            });
        }
    }
    if invocation.callback == super::CallbackKind::Checkpoint && outcome.checkpoint_ref.is_none() {
        issues.push(CallbackOutcomeIssue::MissingCheckpointRef);
    }
    if invocation.callback == super::CallbackKind::Recover && outcome.state_ref.is_none() {
        issues.push(CallbackOutcomeIssue::MissingStateRef);
    }
    for issue in super::validate_typed_effects(manifest, active_generation, active_incarnation, &outcome.effects) {
        issues.push(CallbackOutcomeIssue::Effect(issue));
    }
    debug_assert!(invocation.generation == active_generation || !issues.is_empty());
    debug_assert!(invocation.incarnation == active_incarnation || !issues.is_empty());
    issues
}

fn validate_outcome_refs(field: &'static str, refs: &[String], issues: &mut Vec<CallbackOutcomeIssue>) {
    let before = issues.len();
    if refs.len() > super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push(CallbackOutcomeIssue::TooManyItems {
            field,
            actual: refs.len(),
        });
    }
    if super::duplicates(refs) {
        for reference in refs {
            if refs.iter().filter(|item| *item == reference).count() > 1 {
                issues.push(CallbackOutcomeIssue::DuplicateRef {
                    field,
                    value: reference.clone(),
                });
                break;
            }
        }
    }
    for reference in refs {
        if !super::valid_ref(reference) {
            issues.push(CallbackOutcomeIssue::MalformedRef {
                field,
                value: reference.clone(),
            });
        }
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || refs.len() <= super::MAX_SYSTEM_EXTENSION_ITEMS);
}
