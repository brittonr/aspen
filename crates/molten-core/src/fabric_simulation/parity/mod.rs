#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod verdict;

pub use verdict::*;

use super::*;
const MAX_ORDERING_KEY_BYTES: usize = 256;
const WORKLOAD_DOMAIN: &str = "molten.fabric-simulation.live-workload.v2";

mod model {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;

    pub const MAX_LIVE_WORKLOAD_STEPS: usize = 64;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum OutcomeClass {
        Delivered,
        Rejected,
        Backpressured,
        Delayed,
        Unsupported,
    }

    impl OutcomeClass {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Delivered => "delivered",
                Self::Rejected => "rejected",
                Self::Backpressured => "backpressured",
                Self::Delayed => "delayed",
                Self::Unsupported => "unsupported",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LiveWorkloadStep {
        pub sequence: u64,
        pub class: crate::fabric::FabricPortClass,
        pub request_ref: String,
        pub permitted: Vec<OutcomeClass>,
        pub ordering_key: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LiveWorkload {
        pub workload_ref: String,
        pub steps: Vec<LiveWorkloadStep>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub enum LiveDifferentialIssue {
        EmptyWorkload,
        WorkloadTooLarge { steps: usize, maximum: usize },
        DuplicateSequence(u64),
        MalformedRequestRef(usize),
        EmptyPermittedClasses(usize),
        DuplicatePermittedClass { step: usize, class: OutcomeClass },
        MalformedOrderingKey(usize),
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum DifferentialSide {
        Simulated,
        Live,
    }

    impl DifferentialSide {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Simulated => "simulated",
                Self::Live => "live",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum IncompleteReason {
        NotExecuted,
        Unsupported,
        AdapterUnavailable,
    }

    impl IncompleteReason {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::NotExecuted => "not-executed",
                Self::Unsupported => "unsupported",
                Self::AdapterUnavailable => "adapter-unavailable",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct IncompleteStep {
        pub step: usize,
        pub side: DifferentialSide,
        pub reason: IncompleteReason,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PermittedDivergence {
        pub step: usize,
        pub simulated: OutcomeClass,
        pub live: OutcomeClass,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct OrderingDivergence {
        pub key: String,
        pub simulated: Vec<OutcomeClass>,
        pub live: Vec<OutcomeClass>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct UnpermittedOutcome {
        pub step: usize,
        pub simulated: OutcomeClass,
        pub live: OutcomeClass,
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LiveDifferentialDecision {
    Agreement {
        steps: usize,
    },
    PermittedDivergence {
        divergences: Vec<PermittedDivergence>,
        ordering: Vec<OrderingDivergence>,
    },
    Incomplete {
        incomplete: Vec<IncompleteStep>,
        divergences: Vec<PermittedDivergence>,
    },
    Failure {
        outcome: UnpermittedOutcome,
    },
}

impl LiveDifferentialDecision {
    pub const fn result_kind(&self) -> &'static str {
        match self {
            Self::Agreement { .. } => "agreement",
            Self::PermittedDivergence { .. } => "permitted-divergence",
            Self::Incomplete { .. } => "incomplete",
            Self::Failure { .. } => "failure",
        }
    }
}

/// A bounded executor over declared port-contract requests. One implementation is
/// selected per side; the pure differential never performs I/O itself.
pub trait WorkloadExecutor {
    fn execute_step(&mut self, step: &LiveWorkloadStep) -> Option<OutcomeClass>;
}

pub fn execute_workload<E: WorkloadExecutor>(executor: &mut E, workload: &LiveWorkload) -> Vec<Option<OutcomeClass>> {
    workload.steps.iter().map(|step| executor.execute_step(step)).collect()
}

impl LiveWorkload {
    // r[impl molten.fabric_simulation.live_differential]
    pub fn new(steps: Vec<LiveWorkloadStep>) -> Result<Self, Vec<LiveDifferentialIssue>> {
        let mut issues = Vec::with_capacity(4);
        if steps.is_empty() {
            issues.push(LiveDifferentialIssue::EmptyWorkload);
        }
        if steps.len() > MAX_LIVE_WORKLOAD_STEPS {
            issues.push(LiveDifferentialIssue::WorkloadTooLarge {
                steps: steps.len(),
                maximum: MAX_LIVE_WORKLOAD_STEPS,
            });
        }
        let mut sequences = alloc::collections::BTreeSet::new();
        for (index, step) in steps.iter().enumerate() {
            if !sequences.insert(step.sequence) {
                issues.push(LiveDifferentialIssue::DuplicateSequence(step.sequence));
            }
            if !valid_ref(&step.request_ref) {
                issues.push(LiveDifferentialIssue::MalformedRequestRef(index));
            }
            if step.permitted.is_empty() {
                issues.push(LiveDifferentialIssue::EmptyPermittedClasses(index));
            }
            let mut permitted = alloc::collections::BTreeSet::new();
            for class in &step.permitted {
                if !permitted.insert(*class) {
                    issues.push(LiveDifferentialIssue::DuplicatePermittedClass {
                        step: index,
                        class: *class,
                    });
                }
            }
            if step.ordering_key.as_deref().is_some_and(|key| !valid_ordering_key(key)) {
                issues.push(LiveDifferentialIssue::MalformedOrderingKey(index));
            }
        }
        if !issues.is_empty() {
            return Err(issues);
        }
        let workload_ref = workload_ref(&steps);
        debug_assert_eq!(sequences.len(), steps.len());
        debug_assert!(!steps.is_empty() && steps.len() <= MAX_LIVE_WORKLOAD_STEPS);
        Ok(Self { workload_ref, steps })
    }
}

// r[impl molten.fabric_simulation.collision_free_workload_and_complete_comparison]
fn valid_ordering_key(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_ORDERING_KEY_BYTES && !value.chars().any(char::is_control)
}

// r[impl molten.fabric_simulation.collision_free_workload_and_complete_comparison]
pub(super) fn workload_ref(steps: &[LiveWorkloadStep]) -> String {
    let mut framed = super::framing::FramedDigest::new(WORKLOAD_DOMAIN);
    framed.count(steps.len());
    for step in steps {
        framed.number(step.sequence);
        framed.text(step.class.as_str());
        framed.text(&step.request_ref);
        framed.count(step.permitted.len());
        for class in &step.permitted {
            framed.text(class.as_str());
        }
        framed.optional_text(step.ordering_key.as_deref());
    }
    framed.content_ref()
}

// r[impl molten.fabric_simulation.differential_results]
pub fn adapter_unavailable(workload: &LiveWorkload) -> LiveDifferentialDecision {
    LiveDifferentialDecision::Incomplete {
        incomplete: workload
            .steps
            .iter()
            .enumerate()
            .map(|(step, _)| IncompleteStep {
                step,
                side: DifferentialSide::Live,
                reason: IncompleteReason::AdapterUnavailable,
            })
            .collect(),
        divergences: Vec::new(),
    }
}

pub use model::*;
