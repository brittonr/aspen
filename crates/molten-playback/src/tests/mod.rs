use super::*;

type PredicateDecision = molten_engine_shell::PredicateDecision;
type RuntimeSnapshotAuthorityState = molten_engine_shell::RuntimeSnapshotAuthorityState;
type TestCase = hegel::TestCase;

mod compare;
mod coverage;
mod effectlog;
mod fixture;
mod freshness;
mod multiturn;
mod worldpromotion;
