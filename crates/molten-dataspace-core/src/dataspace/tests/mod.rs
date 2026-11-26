//! Dataspace state-machine tests: turn commit and rollback, facets, recorded effects, restore,
//! causes and service demand.

use super::*;
use crate::predicates::PredicateDecision;
use crate::predicates::RuntimePattern;
use crate::predicates::TurnOutcome;
use crate::turn::RuntimeAssertion as Assertion;
use crate::turn::RuntimeEffect as Effect;
use crate::turn::RuntimeEvent as Event;
use crate::turn::RuntimeStep as Step;
use crate::value::RuntimeValue as Value;

const RECORDED_EFFECT_TEST_SEED: u64 = 7;
const RECORDED_CLOCK_VALUE: u64 = 42;
const RECORDED_RANDOM_VALUE: u64 = 3;
const RECORDED_RANDOM_UPPER: u64 = 10;

mod p001;
mod p002;
mod p003;
mod p004;
mod p005;
mod p006;

use p005::*;
