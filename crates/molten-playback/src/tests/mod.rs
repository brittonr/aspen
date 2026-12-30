use super::*;

type PredicateDecision = molten_engine_shell::PredicateDecision;
type RuntimeSnapshotAuthorityState = molten_engine_shell::RuntimeSnapshotAuthorityState;
type TestCase = hegel::TestCase;

mod compare;
mod coverage;
mod effectlog;
mod freshness;
#[path = "multiturn.rs"]
mod sequence;
mod specimen;
mod worldpromotion;
