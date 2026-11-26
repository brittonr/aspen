//! Turn vocabulary: causes, facet states and recorded effects.

pub mod causality;

/// The lifecycle state of a facet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuntimeFacetState {
    Running,
    Stopped,
}

impl RuntimeFacetState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
        }
    }
}

/// A recorded nondeterministic effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeEffect {
    Clock,
    Random,
}

impl RuntimeEffect {
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeEffect::Clock => "clock",
            RuntimeEffect::Random => "random",
        }
    }
}
