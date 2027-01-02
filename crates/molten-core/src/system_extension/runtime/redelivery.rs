//! Explicit readmission of work at the system-extension boundary.
//!
//! Durable logical work may survive a restart, but it acts only under a fresh
//! delivery claim bound to the current incarnation. Runtime-local work is
//! fenced by the incarnation alone and is never readmitted as durable work.
//! Durable work is never treated as a still-valid callback of a previous
//! instance.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The class of the work being presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WorkClass {
    RuntimeLocal,
    Durable,
}

impl WorkClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RuntimeLocal => "runtime-local",
            Self::Durable => "durable",
        }
    }
}

/// A delivery claim that authorizes a presentation to act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryClaim {
    pub claim_ref: String,
    pub class: WorkClass,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
}

/// The work presented for admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkPresentation {
    pub work_ref: String,
    pub class: WorkClass,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadmissionIssue {
    MalformedWorkRef(String),
    MalformedClaimRef(String),
    MissingClaim,
    ClassMismatch {
        presented: WorkClass,
        claimed: WorkClass,
    },
    StaleGeneration {
        actual: super::Generation,
        active: super::Generation,
    },
    StaleIncarnation {
        actual: super::Incarnation,
        active: super::Incarnation,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmissionAdmission {
    pub work_ref: String,
    pub claim_ref: Option<String>,
    pub class: WorkClass,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
}

/// Admit one presented work item against the executing instance.
///
/// Runtime-local work must carry the current incarnation and never carries a
/// durable claim. Durable work may carry an earlier incarnation, but it needs
/// a claim bound to the current generation and incarnation, and a claim of one
/// class never admits work of the other.
// r[impl molten.system_extension.durable_readmission]
pub fn admit_work_delivery(
    state: &super::LifecycleState,
    presentation: &WorkPresentation,
    claim: Option<&DeliveryClaim>,
) -> Result<ReadmissionAdmission, Vec<ReadmissionIssue>> {
    let mut issues = Vec::new();
    if !super::valid_ref(&presentation.work_ref) {
        issues.push(ReadmissionIssue::MalformedWorkRef(presentation.work_ref.clone()));
    }
    if presentation.generation != state.generation {
        issues.push(ReadmissionIssue::StaleGeneration {
            actual: presentation.generation,
            active: state.generation,
        });
    }
    match presentation.class {
        WorkClass::RuntimeLocal => check_runtime_local(state, presentation, claim, &mut issues),
        WorkClass::Durable => {
            let Some(claim) = claim else {
                issues.push(ReadmissionIssue::MissingClaim);
                return Err(issues);
            };
            check_durable(state, presentation, claim, &mut issues);
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(presentation.generation, state.generation);
    debug_assert!(presentation.class != WorkClass::Durable || claim.is_some());
    Ok(ReadmissionAdmission {
        work_ref: presentation.work_ref.clone(),
        claim_ref: claim.map(|claim| claim.claim_ref.clone()),
        class: presentation.class,
        generation: state.generation,
        incarnation: state.incarnation,
    })
}

fn check_runtime_local(
    state: &super::LifecycleState,
    presentation: &WorkPresentation,
    claim: Option<&DeliveryClaim>,
    issues: &mut Vec<ReadmissionIssue>,
) {
    if let Some(claim) = claim {
        if claim.class != WorkClass::RuntimeLocal {
            issues.push(ReadmissionIssue::ClassMismatch {
                presented: presentation.class,
                claimed: claim.class,
            });
        }
        if !super::valid_ref(&claim.claim_ref) {
            issues.push(ReadmissionIssue::MalformedClaimRef(claim.claim_ref.clone()));
        }
    }
    if presentation.incarnation != state.incarnation {
        issues.push(ReadmissionIssue::StaleIncarnation {
            actual: presentation.incarnation,
            active: state.incarnation,
        });
    }
}

fn check_durable(
    state: &super::LifecycleState,
    presentation: &WorkPresentation,
    claim: &DeliveryClaim,
    issues: &mut Vec<ReadmissionIssue>,
) {
    let before = issues.len();
    if !super::valid_ref(&claim.claim_ref) {
        issues.push(ReadmissionIssue::MalformedClaimRef(claim.claim_ref.clone()));
    }
    if claim.class != WorkClass::Durable {
        issues.push(ReadmissionIssue::ClassMismatch {
            presented: presentation.class,
            claimed: claim.class,
        });
    }
    if claim.generation != state.generation {
        issues.push(ReadmissionIssue::StaleGeneration {
            actual: claim.generation,
            active: state.generation,
        });
    }
    if claim.incarnation != state.incarnation {
        issues.push(ReadmissionIssue::StaleIncarnation {
            actual: claim.incarnation,
            active: state.incarnation,
        });
    }
    if presentation.incarnation > state.incarnation {
        issues.push(ReadmissionIssue::StaleIncarnation {
            actual: presentation.incarnation,
            active: state.incarnation,
        });
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || claim.incarnation == state.incarnation);
}
