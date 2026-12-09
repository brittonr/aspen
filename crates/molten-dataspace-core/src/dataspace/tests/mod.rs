//! Dataspace state-machine tests: turn commit and rollback, facets, recorded effects, restore,
//! causes and service demand.

use super::*;
use crate::datum::*;
use crate::predicates::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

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
